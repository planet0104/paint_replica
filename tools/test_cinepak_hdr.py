"""Test if payload at offset 14 is standard Cinepak bitstream."""
import struct
import os

BASE = os.path.join(os.path.dirname(__file__), "paper")

def analyze(fn):
    with open(os.path.join(BASE, fn), "rb") as f:
        d = f.read()
    w = abs(struct.unpack_from("<i", d, 18)[0])
    h = abs(struct.unpack_from("<i", d, 22)[0])
    p = d[54:]
    total = struct.unpack_from(">H", p, 2)[0]
    comp_size = struct.unpack_from(">H", p, 12)[0]
    body = p[14:14+comp_size]
    print(f"\n{fn}: {w}x{h} total={total} comp_size={comp_size} body_len={len(body)}")
    print(f"  body[0:16]: {body[:16].hex()}")
    if len(body) >= 10:
        flags = body[0]
        enc_size = (body[1] << 16) | (body[2] << 8) | body[3]
        num_strips = struct.unpack_from(">H", body, 8)[0]
        print(f"  cinepak? flags={flags:#x} enc_size={enc_size} num_strips={num_strips}")
    # chunk scan
    off = 0
    chunks = []
    while off + 4 <= len(body) and len(chunks) < 8:
        cid = body[off]
        csz = ((body[off+1] << 16) | (body[off+2] << 8) | body[off+3]) - 4
        chunks.append((off, cid, csz))
        if csz <= 0 or off + 4 + csz > len(body):
            break
        off += 4 + csz
    print(f"  first chunks: {chunks[:6]}")

for fn in ["paper13.dat", "paper1.dat", "paper11.dat"]:
    analyze(fn)
