"""Disassemble ICImageDecompress call path and try ffmpeg decode."""
import struct
import os
import subprocess
import tempfile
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
    vsize, vaddr, rsize, roff = struct.unpack_from("<IIII", data, so + 8)
    sections.append((vaddr, vsize, roff, rsize))


def rva_to_offset(rva):
    for vaddr, vsize, roff, _ in sections:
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


for rva, size, name in [
    (0x14A0, 0x60, "IC helper 14A0"),
    (0x2AF6, 0x80, "string helper"),
    (0x2E4C, 0x100, "error handler 2E4C"),
    (0x3065, 0x100, "func 3065"),
    (0x3105, 0x100, "func 3105"),
    (0x33CE, 0x100, "func 33CE"),
    (0x361B, 0x100, "func 361B"),
    (0x374D, 0x50, "func 374D"),
    (0x2824, 0x20, "entry 2824 area"),
]:
    disasm(rva, size, name)

# Read ICINFO / compressor config at 0xA3E4 - search for actual bitmap template
print("\n=== Search for cvid fourcc in DLL ===")
cvid = b"cvid"
pos = 0
while True:
    pos = data.find(cvid, pos)
    if pos < 0:
        break
    # find RVA
    for vaddr, vsize, roff, _ in sections:
        if roff <= pos < roff + vsize:
            print(f"  file {pos:#x} RVA {vaddr + (pos - roff):#x} context: {data[pos-8:pos+16].hex()}")
            break
    pos += 1

# Read area around 0xa3e4 more carefully
off = rva_to_offset(0xA3E4)
print(f"\nData at 0xA3E4 (256 bytes):")
chunk = data[off : off + 256]
for i in range(0, 256, 16):
    print(f"  {0xA3E4+i:06x}: {chunk[i:i+16].hex()}")

# Try ffmpeg: build minimal AVI with cvid frame
paper = os.path.join(BASE, "paper", "paper1.dat")
with open(paper, "rb") as f:
    bmp = f.read()
w, h = struct.unpack_from("<ii", bmp, 18)
w, h = abs(w), abs(h)
payload = bmp[54:]

# AVI header structures for cvid
# Try passing raw payload to ffmpeg as cinepak


def try_ffmpeg_variants():
    variants = [
        ("raw", payload),
        ("skip2", payload[2:]),
        ("skip4", payload[4:]),
        ("skip20", payload[20:]),
        ("skip32", payload[32:]),
    ]
    for name, pl in variants:
        raw_path = os.path.join(BASE, f"_test_{name}.bin")
        with open(raw_path, "wb") as f:
            f.write(pl)
        out_path = os.path.join(BASE, f"_test_{name}.ppm")
        cmd = [
            "ffmpeg", "-y", "-f", "rawvideo", "-pix_fmt", "bgr24",
            "-s", f"{w}x{h}", "-i", raw_path, out_path
        ]
        # also try as video
        cmd2 = [
            "ffmpeg", "-y", "-c:v", "cinepak", "-i", raw_path, out_path
        ]
        for c in [cmd2]:
            try:
                r = subprocess.run(c, capture_output=True, text=True, timeout=10)
                if r.returncode == 0 and os.path.exists(out_path):
                    print(f"  ffmpeg {name} SUCCESS")
                    return
            except Exception as e:
                pass
    print("  ffmpeg variants failed")


try_ffmpeg_variants()

# Analyze payload header as IC chunk
print("\n=== Payload header fields (LE) ===")
print(f"  u16[0] = {struct.unpack_from('<H', payload, 0)[0]}")
print(f"  u16[1] = {struct.unpack_from('<H', payload, 2)[0]}  (= {struct.unpack_from('<H', payload, 2)[0]} bytes?)")
print(f"  u16[2] = {struct.unpack_from('<H', payload, 4)[0]}  width?")
print(f"  u16[3] = {struct.unpack_from('<H', payload, 6)[0]}  height?")
print(f"  u32[2] = {struct.unpack_from('<I', payload, 8)[0]:#x}")
print(f"  u32[3] = {struct.unpack_from('<I', payload, 12)[0]:#x}")

# Compare paper13 (8x8) header
p13 = os.path.join(BASE, "paper", "paper13.dat")
with open(p13, "rb") as f:
    d13 = f.read()
pl13 = d13[54:]
w13, h13 = abs(struct.unpack_from("<i", d13, 18)[0]), abs(struct.unpack_from("<i", d13, 22)[0])
print(f"\npaper13: {w13}x{h13} payload={len(pl13)}")
print(f"  header: {pl13[:32].hex()}")
print(f"  raw RGB would be {w13*h13*3}")
