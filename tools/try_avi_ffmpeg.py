"""Build AVI with cvid frame and decode via ffmpeg."""
import struct
import os
import subprocess
import tempfile

BASE = os.path.dirname(__file__)
PAPER = os.path.join(BASE, "paper", "paper1.dat")

with open(PAPER, "rb") as f:
    bmp = f.read()

w = abs(struct.unpack_from("<i", bmp, 18)[0])
h = abs(struct.unpack_from("<i", bmp, 22)[0])
payload = bmp[54:]

# BITMAPINFOHEADER for cvid
def make_bmi(w, h, comp=0):
    bmi = bytearray(40)
    struct.pack_into("<I", bmi, 0, 40)
    struct.pack_into("<i", bmi, 4, w)
    struct.pack_into("<i", bmi, 8, h)
    struct.pack_into("<H", bmi, 12, 1)
    struct.pack_into("<H", bmi, 14, 24)
    struct.pack_into("<I", bmi, 16, comp)
    return bytes(bmi)

bmi_cvid = make_bmi(w, h, 0x64697663)
bmi_rgb = make_bmi(w, h, 0)

# AVI RIFF builder (minimal 1-frame cvid)
def fourcc(s):
    return s.encode("ascii")

def make_avi(compressed, width, height, bmi):
    # strh + strf + movi
    strf = bmi
    # AVISTREAMHEADER
    strh = bytearray(56)
    struct.pack_into("<I", strh, 0, 56)  # cb
    struct.pack_into("<4s", strh, 0, b"vids")
    struct.pack_into("<I", strh, 32, 1)  # scale
    struct.pack_into("<I", strh, 36, 15)  # rate 15fps
    struct.pack_into("<I", strh, 20, 0)  # length
    
    # movi chunk
    movi_data = b"00db" + struct.pack("<I", len(compressed)) + compressed
    if len(movi_data) % 2:
        movi_data += b"\x00"
    
    # hdrl
    avih = bytearray(56)
    struct.pack_into("<I", avih, 0, 56)
    struct.pack_into("<I", avih, 24, 1)  # total frames
    struct.pack_into("<I", avih, 32, 0)
    struct.pack_into("<I", avih, 36, width)
    struct.pack_into("<I", avih, 40, height)
    
    strl = b"strh" + struct.pack("<I", len(strh)) + bytes(strh)
    strl += b"strf" + struct.pack("<I", len(strf)) + strf
    if len(strl) % 2:
        strl += b"\x00"
    
    hdrl = b"avih" + struct.pack("<I", 56) + bytes(avih)
    hdrl += b"LIST" + struct.pack("<I", len(strl) + 4) + b"strl" + strl
    if len(hdrl) % 2:
        hdrl += b"\x00"
    
    movi = b"LIST" + struct.pack("<I", len(movi_data) + 4) + b"movi" + movi_data
    
    riff = b"LIST" + struct.pack("<I", len(hdrl) + 4) + b"hdrl" + hdrl
    riff += movi
    if len(riff) % 2:
        riff += b"\x00"
    
    return b"RIFF" + struct.pack("<I", len(riff)) + b"AVI " + riff


variants = [
    ("full_payload", payload),
    ("body14", payload[14:]),
    ("body20", payload[20:]),
]

out_dir = BASE
for name, comp in variants:
    avi = os.path.join(out_dir, f"_test_{name}.avi")
    with open(avi, "wb") as f:
        f.write(make_avi(comp, w, h, bmi_cvid))
    ppm = os.path.join(out_dir, f"_test_{name}.ppm")
    for codec in ["cinepak", ""]:
        cmd = ["ffmpeg", "-y", "-i", avi, "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgr24", ppm]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode == 0 and os.path.exists(ppm):
            sz = os.path.getsize(ppm)
            print(f"SUCCESS {name} -> {sz} bytes (expected {w*h*3})")
            break
        else:
            err = (r.stderr or "")[-200:]
            print(f"FAIL {name}: {err}")

# Also try ffprobe
for name in ["full_payload", "body14"]:
    avi = os.path.join(out_dir, f"_test_{name}.avi")
    r = subprocess.run(["ffprobe", "-hide_banner", avi], capture_output=True, text=True)
    print(f"\nffprobe {name}:\n{r.stderr[:500]}")
