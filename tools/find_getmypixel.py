"""Find ZGDI GetProcAddress and GetMyPixel usage."""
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
    end = exe.index(b"\x00", off)
    return exe[off:end].decode("ascii", errors="replace")


# Find ZGDI.dll string
for s in [b"ZGDI.dll", b"ZGDI.DLL", b"GetMyPixel", b"GetBWPixel", b"SetBWPixel"]:
    pos = 0
    while True:
        pos = exe.find(s, pos)
        if pos < 0:
            break
        rva = None
        for vaddr, vsize, roff, _ in sections:
            if roff <= pos < roff + vsize:
                rva = vaddr + (pos - roff)
                break
        print(f"{s.decode()} @ RVA {rva:#x}")
        pos += 1

# Search push string refs for ZGDI
zgdi = exe.find(b"ZGDI.dll")
if zgdi >= 0:
    for vaddr, vsize, roff, _ in sections:
        if roff <= zgdi < roff + vsize:
            zgdi_rva = vaddr + (zgdi - roff)
            break
    zgdi_va = image_base + zgdi_rva
    pat = b"\x68" + struct.pack("<I", zgdi_va)
    pos = exe.find(pat)
    if pos >= 0:
        for vaddr, vsize, roff, _ in sections:
            if roff <= pos < roff + vsize:
                print(f"push ZGDI.dll @ RVA {vaddr + (pos - roff):#x}")

# Read globals at 43fadc area for canvas size
for va in [0x43fad4, 0x43fad8, 0x43fadc, 0x43fae4, 0x43c280, 0x43c284, 0x43e914]:
    off = va_to_off(va)
    val = struct.unpack_from("<I", exe, off)[0]
    print(f"{va:#x} = {val} ({val:#x})")

# Disassemble 430516 - brush size getter
md = Cs(CS_ARCH_X86, CS_MODE_32)
for fn_va in [0x430516, 0x43053a, 0x4305be, 0x430340]:
    off = va_to_off(fn_va)
    code = exe[off : off + 0x60]
    print(f"\n=== {fn_va:#x} ===")
    for insn in md.disasm(code, fn_va):
        print(f"  {insn.address:08x}: {insn.mnemonic:8s} {insn.op_str}")

# Find fn ptr table for ZGDI - search writes to 43f7f8
target = struct.pack("<I", 0x43f7f8)
pos = 0
count = 0
while count < 5:
    pos = exe.find(target, pos)
    if pos < 0:
        break
    for vaddr, vsize, roff, _ in sections:
        if roff <= pos < roff + vsize:
            print(f"ref 43f7f8 @ RVA {vaddr + (pos - roff):#x}")
            break
    pos += 1
    count += 1
