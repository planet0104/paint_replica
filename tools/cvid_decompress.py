"""
Decompress Kingsoft Paint (金山画王) cvid-compressed BMP payloads.

Format summary (from ZGDI.DLL reverse engineering + ffmpeg verification):
- BMP file: standard 54-byte header, compression fourcc 'cvid' (0x64697663)
- Payload at offset 54 is ICImageCompress / Cinepak (CVID) bitstream
- zDeCompressDIB (RVA 0x1ED0) calls ICImageDecompress from MSVFW32.dll
- Payload begins with a 10-byte Cinepak frame header, optionally followed by
  extra bytes before strip data (ffmpeg accepts the blob as-is from paper*.dat)

Returns bottom-up BGR24 bytes (Windows DIB order), width, height.
"""

from __future__ import annotations

import struct
from typing import List, Tuple

CVID_FOURCC = 0x64697663
BMP_CVID_HEADER_SIZE = 54
CVID_PAYLOAD_HEADER_SIZE = 14  # metadata before raw Cinepak (size/w/h fields)


def _rb16(data: bytes, pos: int) -> int:
    return (data[pos] << 8) | data[pos + 1]


def _rb24(data: bytes, pos: int) -> int:
    return (data[pos] << 16) | (data[pos + 1] << 8) | data[pos + 2]


def _clip_u8(v: int) -> int:
    return 0 if v < 0 else 255 if v > 255 else v


def _decode_codebook(codebook: List[bytearray], chunk_id: int, data: bytes) -> None:
    n = 4 if (chunk_id & 0x04) else 6
    eod = len(data)
    pos = 0
    flag = 0
    mask = 0

    for i in range(256):
        if chunk_id & 0x01:
            mask >>= 1
            if not mask:
                if pos + 4 > eod:
                    break
                flag = struct.unpack(">I", data[pos : pos + 4])[0]
                pos += 4
                mask = 0x80000000

        entry = codebook[i]
        if not (chunk_id & 0x01) or (flag & mask):
            if pos + n > eod:
                break
            if n == 4:
                for k in range(4):
                    y = data[pos]
                    pos += 1
                    entry[k * 3] = y
                    entry[k * 3 + 1] = y
                    entry[k * 3 + 2] = y
            else:
                ys = [data[pos + k] for k in range(4)]
                pos += 4
                u = struct.unpack("b", bytes([data[pos]]))[0]
                pos += 1
                v = struct.unpack("b", bytes([data[pos]]))[0]
                pos += 1
                for k, y in enumerate(ys):
                    r = _clip_u8(y + v * 2)
                    g = _clip_u8(y - (u // 2) - v)
                    b = _clip_u8(y + u * 2)
                    entry[k * 3] = b
                    entry[k * 3 + 1] = g
                    entry[k * 3 + 2] = r
        # else: entry unchanged (copy from previous frame in same strip)


def _put_pixel(frame: bytearray, stride: int, x: int, y: int, w: int, h: int, b: int, g: int, r: int) -> None:
    if 0 <= x < w and 0 <= y < h:
        o = y * stride + x * 3
        frame[o] = b
        frame[o + 1] = g
        frame[o + 2] = r


def _decode_vectors(
    frame: bytearray,
    width: int,
    height: int,
    strip,
    chunk_id: int,
    data: bytes,
) -> None:
    stride = width * 3
    pos = 0
    eod = len(data)
    flag = 0
    mask = 0
    x1, y1, x2, y2 = strip["x1"], strip["y1"], strip["x2"], strip["y2"]

    y = y1
    while y < y2:
        x = x1
        while x < x2:
            if chunk_id & 0x01:
                mask >>= 1
                if not mask:
                    if pos + 4 > eod:
                        return
                    flag = struct.unpack(">I", data[pos : pos + 4])[0]
                    pos += 4
                    mask = 0x80000000

            if not (chunk_id & 0x01) or (flag & mask):
                if not (chunk_id & 0x02):
                    mask >>= 1
                    if not mask:
                        if pos + 4 > eod:
                            return
                        flag = struct.unpack(">I", data[pos : pos + 4])[0]
                        pos += 4
                        mask = 0x80000000

                if (chunk_id & 0x02) or not (flag & mask):
                    if pos >= eod:
                        return
                    p = strip["v1"][data[pos]]
                    pos += 1
                    row_pairs = [(0, 3), (0, 3), (6, 9), (6, 9)]
                    for dy in range(4):
                        o0, o1 = row_pairs[dy]
                        for px in range(2):
                            c = p[o0 : o0 + 3]
                            _put_pixel(frame, stride, x + px, y + dy, width, height, c[0], c[1], c[2])
                        for px in range(2):
                            c = p[o1 : o1 + 3]
                            _put_pixel(frame, stride, x + 2 + px, y + dy, width, height, c[0], c[1], c[2])
                elif flag & mask:
                    if pos + 4 > eod:
                        return
                    cb0 = strip["v4"][data[pos]]
                    cb1 = strip["v4"][data[pos + 1]]
                    cb2 = strip["v4"][data[pos + 2]]
                    cb3 = strip["v4"][data[pos + 3]]
                    pos += 4
                    # 4x4 block layout matches FFmpeg cinepak_decode_vectors (RGB24)
                    rows = [
                        (cb0, 0, cb1, 0),
                        (cb0, 6, cb1, 6),
                        (cb2, 0, cb3, 0),
                        (cb2, 6, cb3, 6),
                    ]
                    for dy in range(4):
                        left, loff, right, roff = rows[dy]
                        for px in range(2):
                            c = left[loff + px * 3 : loff + px * 3 + 3]
                            _put_pixel(frame, stride, x + px, y + dy, width, height, c[0], c[1], c[2])
                        for px in range(2):
                            c = right[roff + px * 3 : roff + px * 3 + 3]
                            _put_pixel(frame, stride, x + 2 + px, y + dy, width, height, c[0], c[1], c[2])
            x += 4
        y += 4


def _decode_strip(frame: bytearray, width: int, height: int, strip, data: bytes) -> None:
    if strip["x2"] > width or strip["y2"] > height:
        raise ValueError("strip coordinates out of range")
    pos = 0
    eod = len(data)
    while pos + 4 <= eod:
        chunk_id = data[pos]
        chunk_size = _rb24(data, pos + 1) - 4
        pos += 4
        if chunk_size < 0:
            raise ValueError("invalid cinepak chunk size")
        chunk = data[pos : pos + chunk_size]
        pos += min(chunk_size, len(data) - pos)

        if chunk_id in (0x20, 0x21, 0x24, 0x25):
            _decode_codebook(strip["v4"], chunk_id, chunk)
        elif chunk_id in (0x22, 0x23, 0x26, 0x27):
            _decode_codebook(strip["v1"], chunk_id, chunk)
        elif chunk_id in (0x30, 0x31, 0x32):
            _decode_vectors(frame, width, height, strip, chunk_id, chunk)
            return


def _new_strip() -> dict:
    return {
        "id": 0,
        "x1": 0,
        "y1": 0,
        "x2": 0,
        "y2": 0,
        "v4": [bytearray(12) for _ in range(256)],
        "v1": [bytearray(12) for _ in range(256)],
    }


CVID_IC_HEADER_SIZE = 14
CVID_STRIP_OFFSET = 22  # IC header (14) + 8-byte strip prefix, then Cinepak chunks


def _cinepak_decode(data: bytes, width: int, height: int) -> bytes:
    if len(data) < CVID_STRIP_OFFSET:
        raise ValueError("cvid payload too short")

    width4 = (width + 3) & ~3
    height4 = (height + 3) & ~3
    frame = bytearray(width4 * height4 * 3)

    strip = _new_strip()
    strip["x1"] = 0
    strip["y1"] = 0
    strip["x2"] = width4
    strip["y2"] = height4
    _decode_strip(frame, width4, height4, strip, data[CVID_STRIP_OFFSET:])

    # Cinepak fills top-down; BMP/DIB expects bottom-up BGR.
    out = bytearray(width * height * 3)
    for y in range(height):
        src_off = y * width4 * 3
        dst_off = (height - 1 - y) * width * 3
        out[dst_off : dst_off + width * 3] = frame[src_off : src_off + width * 3]
    return bytes(out)


def parse_cvid_payload_header(payload: bytes) -> Tuple[int, int, int, int]:
    """Parse 14-byte cvid payload prefix. Returns flags, total_size, width, height."""
    if len(payload) < 14:
        raise ValueError("cvid payload too short for header")
    flags = struct.unpack_from("<H", payload, 0)[0]
    total_size = struct.unpack_from(">H", payload, 2)[0]
    width = payload[5]
    height = payload[7]
    return flags, total_size, width, height


def decompress_cvid_payload(payload: bytes, width: int | None = None, height: int | None = None) -> Tuple[int, int, bytes]:
    """
    Decompress raw cvid payload (bytes after 54-byte BMP header).

    Returns (width, height, bgr_bytes_bottom_up).
    """
    if width is None or height is None:
        _, _, width, height = parse_cvid_payload_header(payload)
    rgb = _cinepak_decode(payload, width, height)
    return width, height, rgb


def decompress_cvid_bmp(data: bytes) -> Tuple[int, int, bytes]:
    """Decompress a cvid BMP/DIB file (includes 54-byte file header)."""
    if len(data) < BMP_CVID_HEADER_SIZE:
        raise ValueError("file too small for BMP header")
    if data[0:2] != b"BM":
        raise ValueError("not a BMP file")
    width = struct.unpack_from("<i", data, 18)[0]
    height = struct.unpack_from("<i", data, 22)[0]
    width, height = abs(width), abs(height)
    comp = struct.unpack_from("<I", data, 30)[0]
    if comp != CVID_FOURCC:
        raise ValueError(f"unsupported compression {comp:#x}")
    payload = data[BMP_CVID_HEADER_SIZE:]
    return decompress_cvid_payload(payload, width, height)


if __name__ == "__main__":
    import os
    import subprocess
    import sys

    base = os.path.dirname(__file__)
    paper = os.path.join(base, "paper", "paper1.dat")
    if len(sys.argv) > 1:
        paper = sys.argv[1]

    with open(paper, "rb") as f:
        bmp = f.read()

    w, h, rgb = decompress_cvid_bmp(bmp)
    print(f"{paper}: {w}x{h} -> {len(rgb)} bytes")
    print(f"  first BGR: {rgb[:12].hex()}")

    # Compare with ffmpeg if available (ffmpeg rawvideo is top-down; we emit bottom-up DIB)
    try:
        from verify_ffmpeg import ffmpeg_decode

        ref_td = ffmpeg_decode(bmp[54:], w, h)
        stride = w * 3
        ref_bu = bytearray(len(ref_td))
        for y in range(h):
            ref_bu[(h - 1 - y) * stride : (h - y) * stride] = ref_td[y * stride : (y + 1) * stride]
        diff = sum(a != b for a, b in zip(rgb, ref_bu))
        print(f"  ffmpeg diff bytes: {diff}/{len(ref_bu)}")
    except Exception as exc:
        print(f"  ffmpeg compare skipped: {exc}")
