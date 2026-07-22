"""Disassemble brush blend and GetProcAddress ZGDI loader."""
import struct
import os
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

BASE = os.path.dirname(__file__)
EXE = os.path.join(BASE, "NEWPAINT.EXE.bak")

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


def rva_to_off(rva):
    for vaddr, vsize, roff, _ in sections:
        if vaddr <= rva < vaddr + vsize:
            return roff + (rva - vaddr)
    return None


def disasm_rva(rva, before=0, after=0x100, label=""):
    off = rva_to_off(rva) - before
    code = exe[off : off + before + after]
    md = Cs(CS_ARCH_X86, CS_MODE_32)
    print(f"\n=== {label} @ RVA {rva:#x} ===")
    for insn in md.disasm(code, image_base + rva - before):
        mark = ""
        if insn.address == image_base + rva:
            mark = " <<<"
        if insn.address >= image_base + rva - before + 0x10:
            print(f"  {insn.address - image_base:06x}: {insn.mnemonic:8s} {insn.op_str}{mark}")


# Brush blend function
disasm_rva(0x6840, 0x80, 0x200, "Brush blend ~6840")

# GetProcAddress call site
disasm_rva(0x31423, 0x40, 0x120, "GetProcAddress @31423")

# Context around LoadLibrary ZGDI
disasm_rva(0x24326, 0x40, 0x180, "LoadLibrary area")

# Search for push "GetMyPixel" before GetProcAddress
getmy = exe.find(b"GetMyPixel\x00")
getmy_rva = None
for vaddr, vsize, roff, _ in sections:
    fo = getmy
    if roff <= fo < roff + vsize:
        getmy_rva = vaddr + (fo - roff)
        break
print(f"GetMyPixel string RVA {getmy_rva:#x}")
getmy_va = image_base + getmy_rva
pos = 0
while True:
    pos = exe.find(b"\x68" + struct.pack("<I", getmy_va), pos)
    if pos < 0:
        break
    rva = None
    for vaddr, vsize, roff, _ in sections:
        if roff <= pos < roff + vsize:
            rva = vaddr + (pos - roff)
            break
    print(f"  push GetMyPixel @ {rva:#x}")
    disasm_rva(rva, 0, 0x40, "GetMyPixel load")
    pos += 1

# Find function start for blend (search back for push ebp)
for start in [0x6800, 0x6820, 0x6830, 0x6840, 0x6850]:
    off = rva_to_off(start)
    if exe[off] == 0x55:  # push ebp
        print(f"Possible func start @ {start:#x}")
