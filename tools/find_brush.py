"""Find GetMyPixel call sites and brush blending in NEWPAINT.EXE.bak."""
import struct
import os
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

BASE = os.path.dirname(__file__)
EXE = os.path.join(BASE, "NEWPAINT.EXE.bak")

with open(EXE, "rb") as f:
    exe = f.read()

pe_off = struct.unpack_from("<I", exe, 0x3C)[0]
num_sections = struct.unpack_from("<H", exe, pe_off + 6)[0]
opt_hdr_size = struct.unpack_from("<H", exe, pe_off + 20)[0]
opt_off = pe_off + 24
image_base = struct.unpack_from("<I", exe, opt_off + 28)[0]
sec_off = opt_off + opt_hdr_size
sections = []
for i in range(num_sections):
    so = sec_off + i * 40
    vsize, vaddr, rsize, roff = struct.unpack_from("<IIII", exe, so + 8)
    sections.append((vaddr, vsize, roff, rsize))


def rva_to_offset(rva):
    for vaddr, vsize, roff, _ in sections:
        if vaddr <= rva < vaddr + vsize:
            return roff + (rva - vaddr)
    return None


def file_to_rva(foff):
    for vaddr, vsize, roff, rsize in sections:
        if roff <= foff < roff + rsize:
            return vaddr + (foff - roff)
    return None


print(f"Image base: {image_base:#x}")

# GetMyPixel IAT RVA = 0x3939c
getmy_iat = 0x3939c
getmy_va = image_base + getmy_iat
pat = b"\xff\x15" + struct.pack("<I", getmy_va)
print(f"GetMyPixel IAT VA: {getmy_va:#x}, pattern: {pat.hex()}")

refs = []
pos = 0
while True:
    pos = exe.find(pat, pos)
    if pos < 0:
        break
    refs.append(pos)
    pos += 1
print(f"GetMyPixel CALL refs: {len(refs)}")
for r in refs:
    rva = file_to_rva(r)
    print(f"  file {r:#x} RVA {rva:#x}")

md = Cs(CS_ARCH_X86, CS_MODE_32)

# Disassemble around each GetMyPixel call
for r in refs[:8]:
    rva = file_to_rva(r)
    start = r - 0x80
    off = start
    code = exe[off : off + 0x120]
    print(f"\n=== Context around GetMyPixel call @ RVA {rva:#x} ===")
    for insn in md.disasm(code, image_base + file_to_rva(off)):
        mark = " <<<" if insn.address == image_base + rva else ""
        print(f"  {insn.address - image_base:06x}: {insn.mnemonic:8s} {insn.op_str}{mark}")

# Search for brush-related: look for imul with small constants, alpha blending patterns
# Common blend: (a*src + (255-a)*dst) / 256 or / 255
# Search for 0xFF nearby division patterns
print("\n=== Search imul/shr blend patterns ===")
# Look for pattern: imul reg, reg; shr reg, 8
for i in range(len(exe) - 4):
    if exe[i] == 0x0F and exe[i + 1] == 0xAF:  # imul
        # check nearby for shr ..., 8
        window = exe[i : i + 20]
        if b"\xc1\xe8\x08" in window or b"\xc1\xea\x08" in window or b"\xd1\xe8" in window:
            rva = file_to_rva(i)
            if rva and 0x10000 < rva < 0x35000:
                pass  # too many

# Search for GetAlphaPixel import (ALPHAGDI)
alpha_iat = 0x39004
alpha_va = image_base + alpha_iat
pat2 = b"\xff\x15" + struct.pack("<I", alpha_va)
pos = 0
alpha_refs = []
while True:
    pos = exe.find(pat2, pos)
    if pos < 0:
        break
    alpha_refs.append(pos)
    pos += 1
print(f"GetAlphaPixel refs: {len(alpha_refs)}")
for r in alpha_refs[:5]:
    print(f"  RVA {file_to_rva(r):#x}")

# Search string 'brush' xrefs - find push offset to string
brush_str_off = exe.find(b"brush")
print(f"\n'brush' string at file {brush_str_off:#x}, RVA {file_to_rva(brush_str_off):#x}")

# Look for references to brush size constants (common sizes: 4, 8, 16, 32, 64)
# Search disasm of large drawing function - find SetBWPixel/GetBWPixel too
setbw_iat = 0x39378
setbw_va = image_base + setbw_iat
pat3 = b"\xff\x15" + struct.pack("<I", setbw_va)
pos = 0
setbw_refs = []
while True:
    pos = exe.find(pat3, pos)
    if pos < 0:
        break
    setbw_refs.append(pos)
    pos += 1
print(f"SetBWPixel refs: {len(setbw_refs)}")

# Disassemble first SetBWPixel context - likely brush drawing
if setbw_refs:
    r = setbw_refs[0]
    rva = file_to_rva(r)
    off = r - 0x100
    code = exe[off : off + 0x200]
    print(f"\n=== SetBWPixel context @ RVA {rva:#x} ===")
    for insn in md.disasm(code, image_base + file_to_rva(off)):
        mark = " <<<" if insn.address == image_base + rva else ""
        if insn.address >= image_base + rva - 0x100 and insn.address <= image_base + rva + 0x80:
            print(f"  {insn.address - image_base:06x}: {insn.mnemonic:8s} {insn.op_str}{mark}")

# Search for DrawAlphaImage
drawalpha_iat = 0x3901c
drawalpha_va = image_base + drawalpha_iat
pat4 = b"\xff\x15" + struct.pack("<I", drawalpha_va)
pos = 0
while True:
    pos = exe.find(pat4, pos)
    if pos < 0:
        break
    print(f"DrawAlphaImage @ RVA {file_to_rva(pos):#x}")
    pos += 1
