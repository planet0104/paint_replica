"""Extended NEWPAINT brush/search analysis."""
import struct
import os
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

BASE = os.path.dirname(__file__)
EXE = os.path.join(BASE, "NEWPAINT.EXE.bak")
ZGDI = os.path.join(BASE, "ZGDI.DLL")

with open(EXE, "rb") as f:
    exe = f.read()

pe_off = struct.unpack_from("<I", exe, 0x3C)[0]
opt_off = pe_off + 24
image_base = struct.unpack_from("<I", exe, opt_off + 28)[0]
num_sections = struct.unpack_from("<H", exe, pe_off + 6)[0]
opt_hdr_size = struct.unpack_from("<H", exe, pe_off + 20)[0]
sec_off = opt_off + opt_hdr_size
sections = []
for i in range(num_sections):
    so = sec_off + i * 40
    vsize, vaddr, rsize, roff = struct.unpack_from("<IIII", exe, so + 8)
    sections.append((vaddr, vsize, roff, rsize))


def file_to_rva(foff):
    for vaddr, vsize, roff, rsize in sections:
        if roff <= foff < roff + rsize:
            return vaddr + (foff - roff)
    return None


# Search push offset to "GetMyPixel" string
getmy_str = exe.find(b"GetMyPixel\x00")
print(f"GetMyPixel string file={getmy_str:#x} RVA={file_to_rva(getmy_str):#x}")
str_va = image_base + file_to_rva(getmy_str)
push_pat = b"\x68" + struct.pack("<I", str_va)
pos = 0
while True:
    pos = exe.find(push_pat, pos)
    if pos < 0:
        break
    print(f"  push offset GetMyPixel @ RVA {file_to_rva(pos):#x}")
    pos += 1

# Search LoadLibrary / GetProcAddress for ZGDI
for s in [b"ZGDI.dll\x00", b"ZGDI.DLL\x00", b"GetProcAddress", b"LoadLibrary"]:
    idx = exe.find(s)
    print(f"{s[:-1].decode()} @ {hex(idx) if idx>=0 else 'none'}")

# Find all FF 15 (call dword ptr) and list unique IAT targets in ZGDI range
iat_start = 0x39000
iat_end = 0x39400
iat_calls = {}
for i in range(len(exe) - 6):
    if exe[i] == 0xFF and exe[i + 1] == 0x15:
        target = struct.unpack_from("<I", exe, i + 2)[0]
        rva = target - image_base
        if iat_start <= rva <= iat_end:
            iat_calls.setdefault(rva, []).append(file_to_rva(i))

print(f"\nIAT calls in ZGDI/ALPHAGDI range:")
import_rva = struct.unpack_from("<I", exe, opt_off + 104)[0]
imp_off = None
for vaddr, vsize, roff, rsize in sections:
    if vaddr <= import_rva < vaddr + vsize:
        imp_off = roff + (import_rva - vaddr)
        break

names = {}
while True:
    ilt_rva, _, _, name_rva, iat_rva = struct.unpack_from("<IIIII", exe, imp_off)
    if ilt_rva == 0 and name_rva == 0:
        break
    name_off = imp_off
    for vaddr, vsize, roff, rsize in sections:
        if vaddr <= name_rva < vaddr + vsize:
            name_off = roff + (name_rva - vaddr)
            break
    dll_name = exe[name_off : exe.index(b"\x00", name_off)].decode()
    thunk_rva = ilt_rva or iat_rva
    for vaddr, vsize, roff, rsize in sections:
        if vaddr <= thunk_rva < vaddr + vsize:
            thunk_off = roff + (thunk_rva - vaddr)
            break
    idx = 0
    while True:
        entry = struct.unpack_from("<I", exe, thunk_off + idx * 4)[0]
        if entry == 0:
            break
        if not (entry & 0x80000000):
            hint_off = None
            for vaddr, vsize, roff, rsize in sections:
                if vaddr <= entry < vaddr + vsize:
                    hint_off = roff + (entry - vaddr)
                    break
            fn = exe[hint_off + 2 : exe.index(b"\x00", hint_off + 2)].decode()
            names[iat_rva + idx * 4] = f"{dll_name}!{fn}"
        idx += 1
    imp_off += 20

for rva, sites in sorted(iat_calls.items()):
    nm = names.get(rva, "?")
    print(f"  {rva:#x} {nm}: {len(sites)} calls, first={sites[0]:#x}")

# Disassemble GetMyPixel if we find calls - try GetAndUnCompDIB instead
for target_name in ["GetAndUnCompDIB", "GetAlphaPixel", "zBitBlt", "BlockCopy"]:
    for rva, nm in names.items():
        if target_name in nm:
            va = image_base + rva
            pat = b"\xff\x15" + struct.pack("<I", va)
            pos = exe.find(pat)
            if pos >= 0:
                print(f"\nFirst call to {nm} @ caller RVA {file_to_rva(pos):#x}")
            break

# Search for brush size in data section - common values
# Look near "brush" string for code references
brush_rva = file_to_rva(exe.find(b"brush"))
brush_va = image_base + brush_rva
for pat in [b"\x68" + struct.pack("<I", brush_va)]:
    pos = exe.find(pat)
    if pos >= 0:
        print(f"push brush string @ {file_to_rva(pos):#x}")

# Analyze GetMyPixel in ZGDI.DLL and callers via export table
with open(ZGDI, "rb") as f:
    zgdi = f.read()
print("\nGetMyPixel in ZGDI:")
print("  Returns BGR as 0x00RRGGBB (from disasm: ah=B, al=G, dl=R -> eax = (G<<8)|R with ah=B... actually:")
print("  mov ah, [ecx] = Blue, mov dl, [ecx+2] = Red, mov al, [ecx+1] = Green")
print("  shl eax, 8; or eax, edx => (Green<<16) | (Blue<<8) | Red? Let's trace:")
print("  ah=B, al=G after mov al,[ecx+1]: eax=0x0000BBGG, dl=R, shl eax,8 -> 0x00BBGG00, or edx -> 0x00BBGG0R")

# Search NEWPAINT for typical alpha blend: imul by alpha then shr 8
md = Cs(CS_ARCH_X86, CS_MODE_32)
# Find functions with pattern: movzx / imul / add / shr
print("\n=== Searching blend-like sequences (imul + shr 8) ===")
blend_sites = []
for i in range(len(exe) - 10):
    if exe[i] == 0x0F and exe[i + 1] == 0xAF:  # imul r,r
        seg = exe[i : i + 15]
        if b"\xc1" in seg:  # shr
            rva = file_to_rva(i)
            if rva and 0x5000 <= rva <= 0x30000:
                blend_sites.append(rva)

# dedupe nearby
filtered = []
for rva in blend_sites:
    if not filtered or rva - filtered[-1] > 0x20:
        filtered.append(rva)
print(f"Found {len(filtered)} candidate sites")
for rva in filtered[:10]:
    off = None
    for vaddr, vsize, roff, rsize in sections:
        if vaddr <= rva < vaddr + vsize:
            off = roff + (rva - vaddr) - 0x30
            break
    if off:
        code = exe[off : off + 0x80]
        print(f"\n  @ RVA {rva:#x}:")
        for insn in md.disasm(code, image_base + file_to_rva(off)):
            if insn.address >= image_base + rva - 0x10 and insn.address <= image_base + rva + 0x20:
                print(f"    {insn.address - image_base:06x}: {insn.mnemonic:8s} {insn.op_str}")
