"""Package a release binary with the project license and launch instructions."""

import argparse
from pathlib import Path
import tarfile
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["windows-x64", "linux-x64"])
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
    name = f"proxmox-desktop-{version}-{args.platform}"
    args.destination.mkdir(parents=True, exist_ok=True)
    if args.platform == "windows-x64":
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
