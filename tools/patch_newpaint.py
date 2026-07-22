import os
import shutil
import subprocess
import sys

DIR = os.path.dirname(__file__)
EXE = os.path.join(DIR, "NEWPAINT.EXE")
BAK = EXE + ".bak"
HEAD_AVI = os.path.join(DIR, "head.avi")
HEAD_AVI_BAK = HEAD_AVI + ".bak"
SHORT_SECONDS = 0.1

WINDOW_REPLACEMENTS = [
    (0x2F2F5, b"\x68\x00\x00\x00\x80", b"\x68\x00\x00\xCF\x00"),
    (0x2F5BE, b"\x68\x00\x00\x00\x80", b"\x68\x00\x00\xCF\x00"),
    (
        0x2F2D8,
        b"\x6A\x00\xFF\xD6\x6A\x01\x8B\xF8\xFF\xD6",
        b"\xBF\x20\x03\x00\x00\xB8\x58\x02\x00\x00",
    ),
    (
        0x2F59C,
        b"\x6A\x00\xA3\xA4\x04\x44\x00\xFF\xD6\x6A\x01\x8B\xF8\xFF\xD6",
        b"\xA3\xA4\x04\x44\x00\xBF\x20\x03\x00\x00\xB8\x58\x02\x00\x00",
    ),
    (0x2F312, b"\x6A\x03", b"\x6A\x01"),
    (0x2F5DE, b"\x6A\x03", b"\x6A\x01"),
]

# Draw at top-left instead of centering on a screen-sized backbuffer.
CENTERING_REPLACEMENTS = [
    (0x2900E, b"\x7F\x0C", b"\xEB\x00"),
    (0x29035, b"\x7F\x0C", b"\xEB\x00"),
]


def apply_bytes(data, offset, old, new):
    actual = bytes(data[offset : offset + len(old)])
    if actual != old:
        raise ValueError(
            f"Unexpected bytes at 0x{offset:X}: {actual.hex()} (expected {old.hex()})"
        )
    data[offset : offset + len(new)] = new


def shorten_head_avi():
    if not os.path.exists(HEAD_AVI):
        print(f"Skip intro trim: {HEAD_AVI} not found")
        return

    if not os.path.exists(HEAD_AVI_BAK):
        shutil.copy2(HEAD_AVI, HEAD_AVI_BAK)

    cmd = [
        "ffmpeg",
        "-y",
        "-ss",
        "0",
        "-t",
        str(SHORT_SECONDS),
        "-i",
        HEAD_AVI_BAK,
        "-c",
        "copy",
        HEAD_AVI,
    ]
    try:
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f"Warning: could not trim head.avi ({exc}). Using existing file.")


def main():
    if not os.path.exists(BAK):
        shutil.copy2(EXE, BAK)

    with open(BAK, "rb") as f:
        data = bytearray(f.read())

    for offset, old, new in WINDOW_REPLACEMENTS:
        apply_bytes(data, offset, old, new)

    for offset, old, new in CENTERING_REPLACEMENTS:
        apply_bytes(data, offset, old, new)

    with open(EXE, "wb") as f:
        f.write(data)

    shorten_head_avi()

    print(f"Patched {EXE}")
    print(f"Backup: {BAK}")
    print("  - Window mode 800x600, resizable, maximizable")
    print("  - Draw offset pinned to top-left (reduces black bars)")
    print(f"  - Intro video trimmed to {SHORT_SECONDS:g}s (head.avi)")


if __name__ == "__main__":
    main()
