"""Find paper name table and help voc mapping in NEWPAINT."""
import os
import struct

BASE = os.path.dirname(__file__)
EXE = os.path.join(BASE, "NEWPAINT.EXE.bak")
with open(EXE, "rb") as f:
    data = f.read()

out = open(os.path.join(BASE, "_paper_research.txt"), "w", encoding="utf-8")

# 1) All format strings with help/tips/paper
out.write("=== path / format strings ===\n")
i = 0
while i < len(data):
    if data[i] >= 0x20 and data[i] < 0x7F:
        j = i
        while j < len(data) and 0x20 <= data[j] < 0x7F:
            j += 1
        s = data[i:j].decode("ascii")
        if any(k in s.lower() for k in ("help", "tips", "paper", "cake", "voc", "thm")):
            out.write(f"  {i:#x}: {s}\n")
        i = j
    else:
        i += 1

# 2) Consecutive null-term GBK runs (12+ entries, each 2-8 han chars)
out.write("\n=== candidate name lists (12+ short GBK strings) ===\n")
seen = set()
for start in range(len(data) - 200):
    strings = []
    p = start
    for _ in range(20):
        if p >= len(data):
            break
        end = data.find(b"\x00", p)
        if end < 0 or end - p > 16 or end == p:
            break
        raw = data[p:end]
        p = end + 1
        if len(raw) < 4:
            break
        try:
            s = raw.decode("gbk")
        except UnicodeDecodeError:
            break
        han = sum(1 for c in s if "\u4e00" <= c <= "\u9fff")
        if han < len(s) // 2:
            break
        strings.append(s)
    if len(strings) >= 12:
        key = tuple(strings[:15])
        if key not in seen:
            seen.add(key)
            out.write(f"  @{start:#x}: {strings[:15]}\n")

# 3) GBK strings anywhere containing paper-related keywords
out.write("\n=== GBK strings with paper-like keywords ===\n")
kw = ("纸", "纹", "布", "绢", "皮", "墙", "毛", "砂", "木", "宣", "棉", "麻", "革", "石", "粉", "蜡", "油", "粗", "细", "平", "滑", "纹", "面", "材")
i = 0
while i < len(data) - 3:
    if 0x81 <= data[i] <= 0xFE:
        j = i
        buf = bytearray()
        while j < len(data) - 1:
            b1, b2 = data[j], data[j + 1]
            ok = (0xA1 <= b1 <= 0xF7 and 0xA1 <= b2 <= 0xFE) or (
                0x81 <= b1 <= 0xFE and ((0x40 <= b2 <= 0x7E) or (0x80 <= b2 <= 0xFE))
            )
            if not ok:
                break
            buf.extend((b1, b2))
            j += 2
        if len(buf) >= 4:
            try:
                s = buf.decode("gbk")
                if any(k in s for k in kw) and len(s) <= 20:
                    out.write(f"  {i:#x}: {s}\n")
            except UnicodeDecodeError:
                pass
        i = j if j > i else i + 1
    else:
        i += 1

# 4) Paper texture stats + export tiny ppm previews for visual ID
out.write("\n=== paper texture stats ===\n")
import sys

sys.path.insert(0, BASE)
from cvid_decompress import decompress_cvid_bmp

paper_dir = os.path.join(BASE, "paper")
preview_dir = os.path.join(BASE, "_paper_previews")
os.makedirs(preview_dir, exist_ok=True)
for fn in sorted(os.listdir(paper_dir)):
    if not fn.endswith(".dat"):
        continue
    w, h, rgb = decompress_cvid_bmp(open(os.path.join(paper_dir, fn), "rb").read())
    lum = [(rgb[i] + rgb[i + 1] + rgb[i + 2]) / 3 for i in range(0, len(rgb), 3)]
    avg = sum(lum) / len(lum)
    var = sum((x - avg) ** 2 for x in lum) / len(lum)
    out.write(f"  {fn}: {w}x{h} avg_lum={avg:.1f} variance={var:.0f}\n")
    # write ppm scaled 4x for inspection
    scale = 4
    pw, ph = w * scale, h * scale
    ppm = bytearray()
    for yy in range(ph):
        for xx in range(pw):
            sx, sy = xx // scale, yy // scale
            i = (sy * w + sx) * 3
            ppm.extend((rgb[i + 2], rgb[i + 1], rgb[i]))  # RGB for ppm
    path = os.path.join(preview_dir, fn.replace(".dat", ".ppm"))
    with open(path, "wb") as f:
        f.write(f"P6\n{pw} {ph}\n255\n".encode())
        f.write(ppm)

out.close()
print("wrote", os.path.join(BASE, "_paper_research.txt"))
