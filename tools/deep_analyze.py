"""Deep analysis of ICImageCompress/Decompress wrappers in ZGDI.DLL."""
import struct
import os
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

BASE = os.path.dirname(__file__)
DLL = os.path.join(BASE, "ZGDI.DLL")

with open(DLL, "rb") as f:
    data = f.read()

pe_off = struct.unpack_from("<I", data, 0x3C)[0]
num_sections = struct.unpack_from("<H", data, pe_off + 6)[0]
opt_hdr_size = struct.unpack_from("<H", data, pe_off + 20)[0]
opt_off = pe_off + 24
sec_off = opt_off + opt_hdr_size
sections = []
for i in range(num_sections):
    so = sec_off + i * 40
    name = data[so : so + 8].rstrip(b"\x00")
    vsize, vaddr, rsize, roff = struct.unpack_from("<IIII", data, so + 8)
    sections.append((name, vaddr, vsize, roff, rsize))


def rva_to_offset(rva):
    for _, vaddr, vsize, roff, _ in sections:
        if vaddr <= rva < vaddr + vsize:
            return roff + (rva - vaddr)
    return None


def disasm(start_rva, size, label=""):
    off = rva_to_offset(start_rva)
    code = data[off : off + size]
    md = Cs(CS_ARCH_X86, CS_MODE_32)
    print(f"\n=== {label} ===")
    for insn in md.disasm(code, 0x10000000 + start_rva):
        print(f"  {insn.address - 0x10000000:06x}: {insn.mnemonic:8s} {insn.op_str}")


# Thunk targets and wrappers
for rva, size, name in [
    (0x2842, 0x200, "IC wrapper 2842"),
    (0x2A73, 0x100, "ICOpen/init 2A73"),
    (0x17F0, 0x100, "ZDIBOpen"),
    (0x2480, 0x100, "GetDIBFile"),
    (0x2818, 0x30, "thunk compress"),
]:
    disasm(rva, size, name)

# Read global data structures
print("\n=== Global data ===")
for rva, name in [
    (0xA3E4, "format template"),
    (0xB108, "IC handle"),
    (0x8194, "IC driver name"),
    (0x8178, "IC driver desc"),
]:
    off = rva_to_offset(rva)
    chunk = data[off : off + 64]
    print(f"{name} @ {rva:#x}: {chunk.hex()}")
    if rva == 0xA3E4:
        # BITMAPINFOHEADER
        size, w, h, planes, bpp = struct.unpack_from("<IiiHH", chunk, 0)
        comp = struct.unpack_from("<I", chunk, 16)[0]
        print(f"  BITMAPINFO: {w}x{abs(h)} bpp={bpp} comp={struct.pack('<I',comp)!r}")

# paper payload - look for Cinepak signature
paper = os.path.join(BASE, "paper", "paper1.dat")
with open(paper, "rb") as f:
    bmp = f.read()
payload = bmp[54:]
print(f"\n=== paper1.dat payload analysis ===")
print(f"Total payload: {len(payload)}")
# Cinepak frames often start with chunk types: 'cvid', 'iD', 'iE', etc.
for i in range(0, min(200, len(payload)), 4):
    tag = payload[i : i + 4]
    if all(32 <= b < 127 for b in tag):
        print(f"  ASCII tag at {i}: {tag!r}")

# Look for cvid chunk inside payload
pos = payload.find(b"cvid")
print(f"  'cvid' in payload at: {pos}")

# First bytes might be AVI-style or custom header before cinepak data
print("\nPayload structure guess:")
print(f"  [0:2]   = {struct.unpack_from('<H', payload, 0)[0]}")
print(f"  [2:4]   = {struct.unpack_from('<H', payload, 2)[0]} (0x{struct.unpack_from('<H', payload, 2)[0]:04x})")
print(f"  [4:8]   = {struct.unpack_from('<I', payload, 4)[0]:#010x}")
print(f"  [8:12]  = {struct.unpack_from('<I', payload, 8)[0]:#010x}")
print(f"  [12:16] = {struct.unpack_from('<I', payload, 12)[0]:#010x}")
print(f"  [16:20] = {struct.unpack_from('<I', payload, 16)[0]:#010x}")

# List all paper*.dat files
paper_dir = os.path.join(BASE, "paper")
if os.path.isdir(paper_dir):
    for fn in sorted(os.listdir(paper_dir)):
        if fn.endswith(".dat"):
            p = os.path.join(paper_dir, fn)
            with open(p, "rb") as f:
                d = f.read()
            w, h = struct.unpack_from("<ii", d, 18)
            comp = struct.unpack_from("<I", d, 30)[0]
            pl = len(d) - 54
            print(f"  {fn}: {abs(w)}x{abs(h)} payload={pl} comp={struct.pack('<I',comp)!r}")
