"""Verify ffmpeg decode and analyze IC/Cinepak payload prefix."""
import struct
import os
import subprocess

BASE = os.path.dirname(__file__)
PAPER_DIR = os.path.join(BASE, "paper")


def make_avi(comp, w, h):
    bmi = bytearray(40)
    struct.pack_into("<I", bmi, 0, 40)
    struct.pack_into("<i", bmi, 4, w)
    struct.pack_into("<i", bmi, 8, h)
    struct.pack_into("<H", bmi, 12, 1)
    struct.pack_into("<H", bmi, 14, 24)
    struct.pack_into("<I", bmi, 16, 0x64697663)
    strf = bytes(bmi)
    strh = bytearray(56)
    struct.pack_into("<4s", strh, 0, b"vids")
    avih = bytearray(56)
    struct.pack_into("<I", avih, 24, 1)
    struct.pack_into("<I", avih, 36, w)
    struct.pack_into("<I", avih, 40, h)
    movi_data = b"00db" + struct.pack("<I", len(comp)) + comp
    if len(movi_data) % 2:
        movi_data += b"\x00"
    strl = b"strh" + struct.pack("<I", 56) + bytes(strh)
    strl += b"strf" + struct.pack("<I", len(strf)) + strf
    hdrl = b"avih" + struct.pack("<I", 56) + bytes(avih)
    hdrl += b"LIST" + struct.pack("<I", len(strl) + 4) + b"strl" + strl
    movi = b"LIST" + struct.pack("<I", len(movi_data) + 4) + b"movi" + movi_data
    riff = b"LIST" + struct.pack("<I", len(hdrl) + 4) + b"hdrl" + hdrl + movi
    return b"RIFF" + struct.pack("<I", len(riff)) + b"AVI " + riff


def ffmpeg_decode(payload, w, h):
    avi = os.path.join(BASE, "_tmp.avi")
    raw = os.path.join(BASE, "_tmp.raw")
    with open(avi, "wb") as f:
        f.write(make_avi(payload, w, h))
    subprocess.run(
        ["ffmpeg", "-y", "-i", avi, "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgr24", raw],
        capture_output=True,
    )
    with open(raw, "rb") as f:
        return f.read()


for fn in ["paper13.dat", "paper1.dat", "paper11.dat"]:
    with open(os.path.join(PAPER_DIR, fn), "rb") as f:
        d = f.read()
    w = abs(struct.unpack_from("<i", d, 18)[0])
    h = abs(struct.unpack_from("<i", d, 22)[0])
    payload = d[54:]
    rgb = ffmpeg_decode(payload, w, h)
    print(f"{fn}: {w}x{h} payload={len(payload)} rgb={len(rgb)} expected={w*h*3}")
    print(f"  first pixels BGR: {rgb[:12].hex()}")
    print(f"  header: {payload[:14].hex()}")

# Find cinepak start inside payload by testing skip values
with open(os.path.join(PAPER_DIR, "paper13.dat"), "rb") as f:
    d = f.read()
w = h = 8
payload = d[54:]
ref = ffmpeg_decode(payload, w, h)
for skip in range(0, 20):
    try:
        rgb = ffmpeg_decode(payload[skip:], w, h)
        if rgb == ref:
            print(f"paper13 skip {skip}: identical to full")
        elif len(rgb) == w * h * 3:
            diff = sum(a != b for a, b in zip(rgb, ref))
            print(f"paper13 skip {skip}: {diff} byte diffs")
    except Exception:
        pass
