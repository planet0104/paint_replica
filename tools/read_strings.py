"""Read ZGDI GetProcAddress names and disassemble pixel blend."""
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


def va_to_off(va):
    rva = va - image_base
    for vaddr, vsize, roff, _ in sections:
        if vaddr <= rva < vaddr + vsize:
            return roff + (rva - vaddr)
    return None


def read_cstring(va):
    off = va_to_off(va)
    if off is None:
        return f"<{va:#x}>"
    end = exe.index(b"\x00", off)
    return exe[off:end].decode("ascii", errors="replace")


for va in [0x43cf30, 0x43cf28, 0x43cf04, 0x43cef8, 0x43cee8, 0x43ced8, 0x43cec8, 0x43cec4, 0x43cea4]:
    print(f"{va:#x}: {read_cstring(va)!r}")

md = Cs(CS_ARCH_X86, CS_MODE_32)

# Brush pixel blend core at 6920
off = va_to_off(0x406920)
code = exe[off : off + 0x300]
print("\n=== Brush draw/blend @ 406920 ===")
for insn in md.disasm(code, 0x406920):
    print(f"  {insn.address:08x}: {insn.mnemonic:8s} {insn.op_str}")
    if insn.address > 0x406c50:
        break

# GetMyPixel call via fn ptr - search call [reg] after loading from 43fxxx
for va_name in [0x43f7f8, 0x43f7fc, 0x43f800, 0x43f804, 0x43f808]:
    off = va_to_off(va_name)
    val = struct.unpack_from("<I", exe, off)[0]
    print(f"Global {va_name:#x} = {val:#x}")

# Find calls to 0x42a9a0 (GetMyPixel wrapper?)
off = va_to_off(0x42a9a0)
code = exe[off : off + 0x80]
print("\n=== 42a9a0 ===")
for insn in md.disasm(code, 0x42a9a0):
    print(f"  {insn.address:08x}: {insn.mnemonic:8s} {insn.op_str}")
