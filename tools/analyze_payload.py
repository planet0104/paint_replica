"""Analyze cvid payload structure and search NEWPAINT for brush code."""
import struct
import os

BASE = os.path.dirname(__file__)


def parse_payload():
    path = os.path.join(BASE, "paper", "paper1.dat")
    with open(path, "rb") as f:
        d = f.read()
    payload = d[54:]
    w, h = struct.unpack_from("<ii", d, 18)
    w, h = abs(w), abs(h)
    print(f"Image: {w}x{h}, payload={len(payload)} bytes")
    # Parse header fields
    off = 0
    fields = []
    while off < min(64, len(payload)):
        val = struct.unpack_from("<I", payload, off)[0]
        fields.append((off, val))
        print(f"  offset {off:3d}: {val:10d} (0x{val:08x})")
        off += 4
    # Try interpreting first bytes
    print("\nAs bytes after header:")
    print(" ", payload[:32].hex())
    # Look for RGB triplets pattern
    print("\nScanning for repeated 3-byte patterns...")
    # The data after offset 32 looks like RGB
    rgb_start = 32
    print(f"Bytes at offset 32: {payload[rgb_start:rgb_start+48].hex()}")
    # Try as palette/indexed?
    print(f"\nByte at various offsets:")
    for o in [0, 2, 4, 8, 12, 16, 20, 24, 28, 32]:
        print(f"  {o}: {payload[o:o+16].hex()}")


def search_newpaint():
    path = os.path.join(BASE, "NEWPAINT.EXE.bak")
    with open(path, "rb") as f:
        exe = f.read()
    print(f"\nNEWPAINT.EXE.bak size: {len(exe)}")

    # Search for string references
    for s in [b"GetMyPixel", b"SetMyPixel", b"brush", b"Brush", b"BLEND", b"blend"]:
        idx = exe.find(s)
        print(f"  string {s!r}: {hex(idx) if idx >= 0 else 'not found'}")

    # ZGDI.DLL imports - find GetMyPixel import
    # Look for push offset patterns to ZGDI
    zgdi_refs = []
    pos = 0
    while True:
        pos = exe.find(b"ZGDI.DLL", pos)
        if pos < 0:
            break
        zgdi_refs.append(pos)
        pos += 1
    print(f"  ZGDI.DLL string refs: {[hex(x) for x in zgdi_refs]}")

    # Find CALL [IAT] to GetMyPixel - search for FF 15 patterns near brush code
    # First find import table
    pe_off = struct.unpack_from("<I", exe, 0x3C)[0]
    num_sections = struct.unpack_from("<H", exe, pe_off + 6)[0]
    opt_hdr_size = struct.unpack_from("<H", exe, pe_off + 20)[0]
    opt_off = pe_off + 24
    import_rva = struct.unpack_from("<I", exe, opt_off + 104)[0]
    print(f"  import dir RVA: {hex(import_rva)}")

    sec_off = opt_off + opt_hdr_size
    sections = []
    for i in range(num_sections):
        so = sec_off + i * 40
        name = exe[so : so + 8].rstrip(b"\x00")
        vsize, vaddr, rsize, roff = struct.unpack_from("<IIII", exe, so + 8)
        sections.append((name, vaddr, vsize, roff, rsize))

    def rva_to_offset(rva):
        for _, vaddr, vsize, roff, _ in sections:
            if vaddr <= rva < vaddr + vsize:
                return roff + (rva - vaddr)
        return None

    imp_off = rva_to_offset(import_rva)
    print("\n  Imports from NEWPAINT:")
    getmy_rva = None
    while True:
        ilt_rva, _, _, name_rva, iat_rva = struct.unpack_from("<IIIII", exe, imp_off)
        if ilt_rva == 0 and name_rva == 0:
            break
        name_off = rva_to_offset(name_rva)
        dll_name = exe[name_off : exe.index(b"\x00", name_off)].decode()
        if "ZGDI" in dll_name.upper() or "GDI" in dll_name:
            print(f"    DLL: {dll_name}")
            thunk_off = rva_to_offset(ilt_rva or iat_rva)
            idx = 0
            while True:
                entry = struct.unpack_from("<I", exe, thunk_off + idx * 4)[0]
                if entry == 0:
                    break
                if not (entry & 0x80000000):
                    hint_off = rva_to_offset(entry)
                    fn_off = hint_off + 2
                    fn = exe[fn_off : exe.index(b"\x00", fn_off)].decode()
                    iat = iat_rva + idx * 4
                    if fn == "GetMyPixel":
                        getmy_rva = iat
                    print(f"      {fn} -> IAT RVA {iat:#x}")
                idx += 1
        imp_off += 20

    if getmy_rva:
        print(f"\n  Searching CALL [GetMyPixel] (FF 15 ...):")
        iat_bytes = struct.pack("<I", 0x00400000 + getmy_rva)  # typical base
        # Actually need image base
        image_base = struct.unpack_from("<I", exe, opt_off + 28)[0]
        iat_va = image_base + getmy_rva
        pat = b"\xff\x15" + struct.pack("<I", iat_va)
        print(f"  Pattern: {pat.hex()} (VA {iat_va:#x})")
        pos = 0
        refs = []
        while len(refs) < 20:
            pos = exe.find(pat, pos)
            if pos < 0:
                break
            refs.append(pos)
            pos += 1
        print(f"  Found {len(refs)} refs at: {[hex(r) for r in refs]}")


if __name__ == "__main__":
    parse_payload()
    search_newpaint()
