"""Find paper texture names/descriptions in NEWPAINT.EXE."""
import os
import re
import struct

BASE = os.path.dirname(__file__)
for name in ("NEWPAINT.EXE.bak", "NEWPAINT.EXE"):
    exe = os.path.join(BASE, name)
    if os.path.exists(exe):
        break
else:
    raise SystemExit("no exe")

with open(exe, "rb") as f:
    data = f.read()

print(f"Using {exe} ({len(data)} bytes)\n")

# All GBK strings length >= 2 han
han_re = re.compile(rb"[\x81-\xfe][\x40-\xfe\x80-\xfe]")
strings_gbk = []
i = 0
while i < len(data) - 1:
    if han_re.match(data, i):
        j = i
        buf = bytearray()
        while j < len(data) - 1 and han_re.match(data, j):
            buf.extend(data[j : j + 2])
            j += 2
        try:
            s = buf.decode("gbk")
            if len(s) >= 2:
                strings_gbk.append((i, s))
        except UnicodeDecodeError:
            pass
        i = j
    else:
        i += 1

print("=== GBK strings (all, deduped) ===")
seen = set()
for off, s in strings_gbk:
    if s in seen:
        continue
    seen.add(s)
    if len(s) <= 30:
        print(f"  {off:#x}: {s}")

# Search for paper%d pattern usages and nearby strings
print("\n=== Context around 'paper' path ===")
for pat in [b"%spaper%d.dat", b"paper\\", b"\\paper\\"]:
    pos = data.find(pat)
    if pos >= 0:
        chunk = data[pos - 64 : pos + 128]
        print(f"{pat!r} @ {pos:#x}")
        # printable
        for m in re.finditer(rb"[\x20-\x7e\u4e00-\u9fff]{3,}", chunk):
            pass

# Look for table of 15 consecutive string pointers or fixed strings
print("\n=== Search English texture-like words ===")
keywords = [
    b"canvas", b"water", b"rice", b"cloth", b"silk", b"cotton",
    b"rough", b"smooth", b"grain", b"wall", b"wood", b"sand",
    b"paper", b"texture", b"watercolor", b"sketch", b"parchment",
    b"linen", b"burlap", b"fabric", b"stone", b"concrete",
]
for kw in keywords:
    pos = 0
    while True:
        pos = data.lower().find(kw.lower(), pos)
        if pos < 0:
            break
        ctx = data[max(0, pos - 20) : pos + len(kw) + 40]
        asc = re.findall(rb"[\x20-\x7e]{3,}", ctx)
        if asc:
            print(f"  {kw.decode()}: {pos:#x} -> {[a.decode() for a in asc]}")
        pos += 1

# paper dir listing
paper_dir = os.path.join(BASE, "paper")
if os.path.isdir(paper_dir):
    print("\n=== paper/*.dat files ===")
    for fn in sorted(os.listdir(paper_dir)):
        if fn.endswith(".dat"):
            p = os.path.join(paper_dir, fn)
            print(f"  {fn}: {os.path.getsize(p)} bytes")

# Try decode paper textures and describe average color/texture size from header
print("\n=== paper texture dimensions (from cvid header) ===")
sys_path = os.path.join(BASE, "cvid_decompress.py")
if os.path.isdir(paper_dir):
    for fn in sorted(os.listdir(paper_dir)):
        if not fn.endswith(".dat"):
            continue
        p = os.path.join(paper_dir, fn)
        with open(p, "rb") as f:
            d = f.read()
        if len(d) >= 8:
            w, h = struct.unpack_from("<HH", d, 0)
            print(f"  {fn}: {w}x{h}")

# Search for 15-entry UI resource - look for repeated short GBK strings in sequence
print("\n=== Possible paper name clusters (3+ short GBK strings within 512 bytes) ===")
for i in range(len(strings_gbk) - 2):
    offs = [strings_gbk[j][0] for j in range(i, min(i + 20, len(strings_gbk)))]
    texts = [strings_gbk[j][1] for j in range(i, min(i + 20, len(strings_gbk)))]
    if len(texts) >= 5 and all(len(t) <= 6 for t in texts[:5]):
        span = offs[4] - offs[0]
        if span < 512 and all("\u4e00" <= c <= "\u9fff" for t in texts[:5] for c in t):
            block = " | ".join(texts[:8])
            if block not in seen:
                print(f"  @{offs[0]:#x}: {block}")
