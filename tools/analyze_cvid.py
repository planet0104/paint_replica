"""Temporary analysis script for cvid format."""
import struct
import os

BASE = os.path.dirname(__file__)


def analyze_paper():
    path = os.path.join(BASE, "paper", "paper1.dat")
    with open(path, "rb") as f:
        d = f.read()
    print("paper1.dat size:", len(d))
    print("header hex:", d[:54].hex())
    if d[:2] == b"BM":
        fsize, _, _, off = struct.unpack_from("<IHHI", d, 0)
        dib_size, w, h, planes, bpp = struct.unpack_from("<IiiHH", d, 14)
        comp = struct.unpack_from("<I", d, 30)[0]
        comp4 = struct.pack("<I", comp).decode("latin1")
        print(
            f"BM size={fsize} offset={off} dib={dib_size} {w}x{abs(h)} "
            f"planes={planes} bpp={bpp} comp={comp:#010x} ({comp4!r})"
        )
        print("payload size:", len(d) - 54)
        print("payload first 128:", d[54 : 54 + 128].hex())
        expected = abs(w) * abs(h) * 3
        print("expected raw RGB:", expected)


def analyze_dll():
    path = os.path.join(BASE, "ZGDI.DLL")
    with open(path, "rb") as f:
        dll_data = f.read()
    print("\nZGDI.DLL size:", len(dll_data))
    for name in [b"zDeCompressDIB", b"zCompressDIB", b"cvid", b"GetMyPixel"]:
        idx = dll_data.find(name)
        print(f"  {name.decode()}: {hex(idx) if idx >= 0 else 'not found'}")

    # PE parse for exports
    if dll_data[:2] == b"MZ":
        pe_off = struct.unpack_from("<I", dll_data, 0x3C)[0]
        print(f"PE offset: {hex(pe_off)}")
        if dll_data[pe_off : pe_off + 4] == b"PE\x00\x00":
            num_sections = struct.unpack_from("<H", dll_data, pe_off + 6)[0]
            opt_hdr_size = struct.unpack_from("<H", dll_data, pe_off + 20)[0]
            opt_off = pe_off + 24
            magic = struct.unpack_from("<H", dll_data, opt_off)[0]
            print(f"  sections={num_sections} magic={hex(magic)}")
            export_rva = struct.unpack_from("<I", dll_data, opt_off + 96)[0]
            export_size = struct.unpack_from("<I", dll_data, opt_off + 100)[0]
            print(f"  export dir RVA={hex(export_rva)} size={export_size}")
            image_base = struct.unpack_from("<I", dll_data, opt_off + 28)[0]
            print(f"  image base={hex(image_base)}")

            # sections
            sec_off = opt_off + opt_hdr_size
            sections = []
            for i in range(num_sections):
                so = sec_off + i * 40
                name = dll_data[so : so + 8].rstrip(b"\x00").decode("ascii", errors="replace")
                vsize, vaddr, rsize, roff = struct.unpack_from("<IIII", dll_data, so + 8)
                sections.append((name, vaddr, vsize, roff, rsize))
                print(f"  section {name}: VA={hex(vaddr)} VS={vsize} RO={hex(roff)} RS={rsize}")

            def rva_to_offset(rva):
                for name, vaddr, vsize, roff, rsize in sections:
                    if vaddr <= rva < vaddr + vsize:
                        return roff + (rva - vaddr)
                return None

            exp_off = rva_to_offset(export_rva)
            if exp_off:
                n_funcs = struct.unpack_from("<I", dll_data, exp_off + 20)[0]
                n_names = struct.unpack_from("<I", dll_data, exp_off + 24)[0]
                addr_funcs = struct.unpack_from("<I", dll_data, exp_off + 28)[0]
                addr_names = struct.unpack_from("<I", dll_data, exp_off + 32)[0]
                addr_ord = struct.unpack_from("<I", dll_data, exp_off + 36)[0]
                print(f"\nExports: {n_funcs} funcs, {n_names} names")
                for i in range(n_names):
                    name_rva = struct.unpack_from("<I", dll_data, rva_to_offset(addr_names) + i * 4)[0]
                    name_off = rva_to_offset(name_rva)
                    end = dll_data.index(b"\x00", name_off)
                    ename = dll_data[name_off:end].decode("ascii", errors="replace")
                    ordinal = struct.unpack_from("<H", dll_data, rva_to_offset(addr_ord) + i * 2)[0]
                    func_rva = struct.unpack_from(
                        "<I", dll_data, rva_to_offset(addr_funcs) + ordinal * 4
                    )[0]
                    print(f"  {ename}: ordinal={ordinal} RVA={hex(func_rva)}")

            # dump zDeCompressDIB at RVA 0x1ed0
            target_rva = 0x1ED0
            file_off = rva_to_offset(target_rva)
            print(f"\nzDeCompressDIB at RVA {hex(target_rva)} -> file offset {hex(file_off)}")
            chunk = dll_data[file_off : file_off + 512]
            print("first 512 bytes:")
            for i in range(0, len(chunk), 16):
                hexpart = " ".join(f"{b:02x}" for b in chunk[i : i + 16])
                print(f"  {target_rva + i:06x}: {hexpart}")


if __name__ == "__main__":
    analyze_paper()
    analyze_dll()
