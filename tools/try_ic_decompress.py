"""Try Windows ICImageDecompress via ctypes to decode cvid."""
import struct
import os
import ctypes
from ctypes import wintypes

BASE = os.path.dirname(__file__)
PAPER = os.path.join(BASE, "paper", "paper1.dat")

with open(PAPER, "rb") as f:
    bmp = f.read()

w = abs(struct.unpack_from("<i", bmp, 18)[0])
h = abs(struct.unpack_from("<i", bmp, 22)[0])
payload = bmp[54:]

# Parse payload sub-header
flags, psize, pw, ph = struct.unpack_from("<HHHH", payload, 0)
print(f"Payload header: flags={flags} size={psize} {pw}x{ph}")

kernel32 = ctypes.windll.kernel32
msvfw32 = ctypes.windll.LoadLibrary("msvfw32.dll")

# ICOpen(icinfo) - use ICINFO for cvid
ICDECOMPRESS = 0x00004000
ICMODE_DECOMPRESS = 4

# ICOpen(fccType, fccHandler, wMode)
# ICTYPE_VIDEO = mmioFOURCC('v','i','d','c') = 0x64637669
# ICCOMPRESSOR cvid = 0x64697663
fcc_type = 0x64637669  # vidc
fcc_handler = 0x64697663  # cvid
ICOpen = msvfw32.ICOpen
ICOpen.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.WORD]
ICOpen.restype = wintypes.HANDLE

hic = ICOpen(fcc_type, fcc_handler, ICMODE_DECOMPRESS)
print(f"ICOpen cvid: {hic}")

if not hic or hic == 1:  # 1 might be error
    # try decompress all
    hic = ICOpen(fcc_type, 0, ICMODE_DECOMPRESS)
    print(f"ICOpen any: {hic}")

GlobalAlloc = kernel32.GlobalAlloc
GlobalLock = kernel32.GlobalLock
GlobalUnlock = kernel32.GlobalUnlock
GlobalFree = kernel32.GlobalFree
GMEM_MOVEABLE = 0x0002
GMEM_ZEROINIT = 0x0040

# Build BITMAPINFOHEADER for input (compressed cvid)
BI_RGB = 0
BI_CVID = 0x64697663

def make_bmi(width, height, bpp, compression, extra=0):
    size = 40 + extra
    buf = bytearray(size)
    struct.pack_into("<I", buf, 0, 40)  # biSize
    struct.pack_into("<i", buf, 4, width)
    struct.pack_into("<i", buf, 8, height)
    struct.pack_into("<H", buf, 12, 1)  # planes
    struct.pack_into("<H", buf, 14, bpp)
    struct.pack_into("<I", buf, 16, compression)
    struct.pack_into("<I", buf, 20, 0)  # biSizeImage
    return bytes(buf)


def try_decompress(compressed, in_w, in_h, skip_header):
    comp_data = compressed[skip_header:]
    in_bmi = make_bmi(in_w, in_h, 24, BI_CVID)
    out_bmi = make_bmi(in_w, in_h, 24, BI_RGB)
    out_size = in_w * in_h * 3

    in_bits = (ctypes.c_char * len(comp_data))(*comp_data)
    out_bits = (ctypes.c_char * out_size)()

    ICImageDecompress = msvfw32.ICImageDecompress
    ICImageDecompress.argtypes = [
        wintypes.HANDLE,
        wintypes.UINT,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_void_p,
    ]
    ICImageDecompress.restype = ctypes.c_void_p

    in_bmi_buf = (ctypes.c_char * len(in_bmi))(*in_bmi)
    out_bmi_buf = (ctypes.c_char * len(out_bmi))(*out_bmi)

    for flags in [0, ICDECOMPRESS]:
        result = ICImageDecompress(
            hic,
            flags,
            ctypes.byref(in_bmi_buf),
            ctypes.byref(in_bits),
            ctypes.byref(out_bmi_buf),
            ctypes.byref(out_bits),
        )
        print(f"  skip={skip_header} flags={flags:#x} result={result}")
        if result:
            # check if output has non-zero data
            nz = sum(1 for b in out_bits[:100] if b)
            print(f"    non-zero in first 100 bytes: {nz}")
            if nz > 0:
                return bytes(out_bits)
    return None


if hic and hic != 1:
    for skip in [0, 10, 12, 14, 16, 20, 24, 32]:
        rgb = try_decompress(payload, pw, ph, skip)
        if rgb and any(rgb):
            print(f"SUCCESS with skip={skip}")
            break

    ICClose = msvfw32.ICClose
    ICClose(hic)

# Also try with full BMP including header as input
print("\nTry ICDecompress alternative...")
# List available codecs
ICInfo = msvfw32.ICInfo
# ICINFO structure
class ICINFO(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD),
        ("fccType", wintypes.DWORD),
        ("fccHandler", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("dwVersion", wintypes.DWORD),
        ("dwVersion2", wintypes.DWORD),
        ("szName", ctypes.c_char * 16),
        ("szDescription", ctypes.c_char * 128),
        ("szDriver", ctypes.c_char * 128),
    ]

icinfo = ICINFO()
icinfo.dwSize = ctypes.sizeof(ICINFO)
i = 0
while ICInfo(fcc_type, i, ctypes.byref(icinfo)):
    print(f"  codec {i}: handler={icinfo.fccHandler:#010x} name={icinfo.szName} desc={icinfo.szDescription[:40]}")
    i += 1
