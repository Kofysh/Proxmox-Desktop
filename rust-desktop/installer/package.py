"""Package a release binary with the project license and launch instructions."""

import argparse
from pathlib import Path
import tarfile
import struct
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile


def binary_platform(binary: Path) -> str:
    with binary.open("rb") as file:
        header = file.read(64)
        if header[:4] == b"\x7fELF" and len(header) >= 20 and header[4:6] == b"\x02\x01":
            machine = struct.unpack_from("<H", header, 18)[0]
            if machine in (62, 183):
                return "linux-x64" if machine == 62 else "linux-arm64"
        if header[:2] == b"MZ" and len(header) == 64:
            file.seek(struct.unpack_from("<I", header, 60)[0])
            pe = file.read(6)
            if pe[:4] == b"PE\0\0" and len(pe) == 6:
                machine = struct.unpack_from("<H", pe, 4)[0]
                if machine in (0x8664, 0xAA64):
                    return "windows-x64" if machine == 0x8664 else "windows-arm64"
    raise ValueError(f"Unsupported executable architecture: {binary}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["windows-x64", "linux-x64", "windows-arm64", "linux-arm64"])
    parser.add_argument("binary", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    desktop = Path(__file__).resolve().parents[1]
    with (desktop / "app/Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]

    files = [args.binary, desktop / "README.md", desktop.parent / "LICENSE"]
    files.extend(sorted((desktop / "app/fonts").glob("*-OFL.txt")))
    for path in files:
        if not path.is_file():
            parser.error(f"Missing file: {path}")
    try:
        actual = binary_platform(args.binary)
    except ValueError as error:
        parser.error(str(error))
    if actual != args.platform:
        parser.error(f"Requested {args.platform}, but binary is {actual}")
    name = f"proxmox-desktop-{version}-{args.platform}"
    args.destination.mkdir(parents=True, exist_ok=True)
    if args.platform.startswith("windows-"):
        output = args.destination / f"{name}.zip"
        with ZipFile(output, "w", compression=ZIP_DEFLATED) as archive:
            for path in files:
                archive.write(path, f"{name}/{path.name}")
    else:
        output = args.destination / f"{name}.tar.gz"
        with tarfile.open(output, "w:gz") as archive:
            for path in files:
                archive.add(path, arcname=f"{name}/{path.name}")
    print(output)


if __name__ == "__main__":
    main()
