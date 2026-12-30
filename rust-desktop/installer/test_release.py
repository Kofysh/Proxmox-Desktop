import tempfile
import tomllib
import unittest
from pathlib import Path
from release import assemble, digest


class ReleaseTests(unittest.TestCase):
    def test_release(self):
        version = tomllib.loads((Path(__file__).resolve().parents[1] / "app/Cargo.toml").read_text())["package"]["version"]
        with tempfile.TemporaryDirectory() as root:
            source = Path(root) / "in"
            dest = Path(root) / "out"
            for arch in ("x64", "arm64"):
                for os, suffix in (("linux", "tar.gz"), ("windows", "zip")):
                    for variant in (["", "embedded-console-"] if arch == "x64" else [""]):
                        folder = source / f"proxmox-desktop-{variant}{os}-{arch}"
                        folder.mkdir(parents=True)
                        formats = [suffix]
                        if os == "linux" and not variant:
                            formats += ["flatpak", "deb", "rpm", "pkg.tar.zst"]
                        for ext in formats:
                            (folder / f"proxmox-desktop-{version}-{os}-{arch}.{ext}").write_text(folder.name)
            installer = source / "proxmox-desktop-windows-x64" / f"proxmox-desktop-{version}-setup-win-x64.exe"
            installer.write_bytes(b"fixture")
            with self.assertRaises(ValueError):
                assemble(source, dest, "v1.0")
            assemble(source, dest, "rust-v" + version)
            self.assertEqual(len((dest / "SHA256SUMS").read_text().splitlines()), 16)
            for arch in ("x64", "arm64"):
                self.assertIn(digest(dest / f"proxmox-desktop-{version}-linux-{arch}.tar.gz"), (dest / "PKGBUILD").read_text())
