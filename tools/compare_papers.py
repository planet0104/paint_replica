"""Compare paper*.dat payloads and analyze header format."""
import struct
import os

BASE = os.path.join(os.path.dirname(__file__), "paper")

files = sorted(f for f in os.listdir(BASE) if f.endswith(".dat"))
print(f"{'file':12s} {'wxh':>10s} {'psize':>6s} {'hdr_w':>4s} {'hdr_h':>4s} {'f8':>6s} {'f10':>6s} {'f12':>6s} {'rest':>6s}")
for fn in files:
    with open(os.path.join(BASE, fn), "rb") as f:
        d = f.read()
    w = abs(struct.unpack_from("<i", d, 18)[0])
    h = abs(struct.unpack_from("<i", d, 22)[0])
    p = d[54:]
    flags, psize = struct.unpack_from("<HH", p, 0)
    # try byte-pair width/height
    hw, hh = p[5], p[7]
    f8 = struct.unpack_from("<H", p, 8)[0]
    f10 = struct.unpack_from("<H", p, 10)[0]
    f12 = struct.unpack_from("<H", p, 12)[0]
    print(f"{fn:12s} {w}x{h:>3d} {psize:6d} {hw:4d} {hh:4d} {f8:6d} {f10:6d} {f12:6d} {len(p)-14:6d}")

# paper13 full dump
with open(os.path.join(BASE, "paper13.dat"), "rb") as f:
    d = f.read()
p = d[54:]
print("\npaper13 payload hex:")
for i in range(0, len(p), 16):
    print(f"  {i:04x}: {p[i:i+16].hex()}")

# Check if data after header is standard Cinepak (starts with size word + 'cvid')
for fn in ["paper13.dat", "paper1.dat"]:
    with open(os.path.join(BASE, fn), "rb") as f:
        d = f.read()
    p = d[54:]
    for skip in range(0, 40, 2):
        chunk = p[skip:]
        if len(chunk) >= 4:
            tag = chunk[2:6] if len(chunk) >= 6 else b""
            w0 = struct.unpack_from("<H", chunk, 0)[0] if len(chunk) >= 2 else 0
            print(f"{fn} skip={skip:2d}: first4={chunk[:4].hex()} word0={w0} tag={chunk[2:6]}")

# Try to find if payload is XOR or delta encoded RGB
with open(os.path.join(BASE, "paper13.dat"), "rb") as f:
    p = f.read()[54:]
# skip 14 byte header based on pattern
hdr = 14
comp = p[hdr:]
print(f"\npaper13 compressed body {len(comp)} bytes, raw would be 192")
