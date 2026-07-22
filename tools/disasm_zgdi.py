"""Disassemble ZGDI.DLL decompression routines."""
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


def disasm_range(start_rva, size, label=""):
    off = rva_to_offset(start_rva)
    code = data[off : off + size]
    md = Cs(CS_ARCH_X86, CS_MODE_32)
    md.detail = True
    print(f"\n=== {label} RVA {start_rva:#x} ===")
    for insn in md.disasm(code, 0x10000000 + start_rva):
        print(f"  {insn.address - 0x10000000:06x}: {insn.mnemonic:8s} {insn.op_str}")


FUNCTIONS = [
    (0x1ED0, 0x80, "zDeCompressDIB"),
    (0x1D70, 0x120, "zDefCompressDIB"),
    (0x1DF0, 0xE0, "zCompressDIB"),
    (0x27A0, 0x300, "GetAndUnCompDIB"),
    (0x1A10, 0x80, "FindDIBBits"),
    (0x2630, 0x100, "WriteDIB"),
    (0x1500, 0x40, "GetMyPixel"),
]

for rva, size, name in FUNCTIONS:
    disasm_range(rva, size, name)

print("\n=== Imports ===")
import_rva = struct.unpack_from("<I", data, opt_off + 104)[0]
imp_off = rva_to_offset(import_rva)
while True:
    ilt_rva, _, _, name_rva, iat_rva = struct.unpack_from("<IIIII", data, imp_off)
    if ilt_rva == 0 and name_rva == 0:
        break
    name_off = rva_to_offset(name_rva)
    dll_name = data[name_off : data.index(b"\x00", name_off)].decode()
    print(f"  DLL: {dll_name}")
    thunk_off = rva_to_offset(ilt_rva or iat_rva)
    idx = 0
    while True:
        entry = struct.unpack_from("<I", data, thunk_off + idx * 4)[0]
        if entry == 0:
            break
        if not (entry & 0x80000000):
            hint_off = rva_to_offset(entry)
            fn_off = hint_off + 2
            fn = data[fn_off : data.index(b"\x00", fn_off)].decode()
            print(f"    {fn} -> IAT {iat_rva + idx * 4:#x}")
        idx += 1
    imp_off += 20
