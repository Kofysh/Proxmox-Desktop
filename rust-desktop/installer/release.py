"""Collect portable and native packages and generate a checksummed Arch recipe."""
import hashlib
import re
import shutil
import sys
import tomllib
from pathlib import Path


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def assemble(source, dest, tag):
    manifest = Path(__file__).resolve().parents[1] / "app/Cargo.toml"
    version = tomllib.loads(manifest.read_text())["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or tag != "rust-v" + version:
        raise ValueError("Rust release tag must match the app version")
    dest.mkdir(parents=True, exist_ok=False)
    for folder in sorted(source.glob("proxmox-desktop-*")):
        for path in folder.iterdir():
            if not path.is_file() or path.name == "SHA256SUMS":
                continue
            name = path.name
            if "embedded-console" in folder.name:
                name = name.replace("-linux-", "-embedded-linux-").replace("-windows-", "-embedded-windows-")
            if not re.fullmatch(r"proxmox-desktop[-_][a-zA-Z0-9._-]+", name) or (dest / name).exists():
                raise ValueError("Unexpected or duplicate package: " + name)
            shutil.copyfile(path, dest / name)
    for arch in ["x64", "arm64"]:
        for suffix in [f"windows-{arch}.zip",f"linux-{arch}.tar.gz",f"linux-{arch}.flatpak"]:
            if not (dest / f"proxmox-desktop-{version}-{suffix}").is_file():
                raise ValueError("Missing " + suffix)
    for suffix in ["embedded-linux-x64.tar.gz", "embedded-windows-x64.zip", "setup-win-x64.exe"]:
        if not (dest / f"proxmox-desktop-{version}-{suffix}").is_file():
            raise ValueError("Missing " + suffix)
    for suffix in ["deb", "rpm", "pkg.tar.zst"]:
        if len(list(dest.glob("*." + suffix))) != 2:
            raise ValueError("Missing architecture for " + suffix)
    recipe = Path(__file__).with_name("PKGBUILD.in").read_text().replace("@VERSION@",version)
    for arch in ["x64", "arm64"]:
        recipe = recipe.replace("@" + arch + "@",digest(dest / f"proxmox-desktop-{version}-linux-{arch}.tar.gz"))
    (dest / "PKGBUILD").write_text(recipe)
    sums = "".join(f"{digest(p)}  {p.name}\n" for p in sorted(dest.iterdir()))
    (dest / "SHA256SUMS").write_text(sums)


if __name__ == "__main__":
    assemble(Path(sys.argv[1]),Path(sys.argv[2]),sys.argv[3])
