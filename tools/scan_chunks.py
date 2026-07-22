"""Find Cinepak chunk signatures in cvid payload."""
import os

BASE = os.path.join(os.path.dirname(__file__), "paper")

with open(os.path.join(BASE, "paper13.dat"), "rb") as f:
    p = f.read()[54:]

print("payload", len(p), p[:32].hex())
for off in range(len(p)):
    b = p[off]
    if b in range(0x20, 0x33):
        sz = (p[off + 1] << 16) | (p[off + 2] << 8) | p[off + 3] if off + 4 <= len(p) else -1
        print(f"  chunk candidate @{off}: id={b:#x} size_field={sz}")

print("\npaper1 scan first 20 chunks:")
with open(os.path.join(BASE, "paper1.dat"), "rb") as f:
    p = f.read()[54:]
found = 0
for off in range(len(p)):
    b = p[off]
    if b in (0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x30, 0x31, 0x32):
        sz = (p[off + 1] << 16) | (p[off + 2] << 8) | p[off + 3] if off + 4 <= len(p) else -1
        if 4 < sz < len(p):
            print(f"  @{off}: id={b:#04x} sz={sz}")
            found += 1
            if found >= 15:
                break
