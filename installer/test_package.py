import struct
import subprocess
import sys
import tarfile
import tomllib
from zipfile import ZipFile
import tempfile
import unittest
from pathlib import Path

from package import binary_platform


class ArchitectureTests(unittest.TestCase):
    def identify(self, body):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "app"
            binary.write_bytes(body)
            return binary_platform(binary)

    def test_elf(self):
        for machine, expected in [(62, "linux-x64"), (183, "linux-arm64")]:
            body = bytearray(64)
            body[:6] = b"\x7fELF\x02\x01"
            struct.pack_into("<H", body, 18, machine)
            self.assertEqual(self.identify(body), expected)

    def test_pe(self):
        for machine, expected in [(0x8664, "windows-x64"), (0xAA64, "windows-arm64")]:
            body = bytearray(70)
            body[:2] = b"MZ"
            struct.pack_into("<I", body, 60, 64)
            body[64:68] = b"PE\0\0"
            struct.pack_into("<H", body, 68, machine)
            self.assertEqual(self.identify(body), expected)

    def test_invalid_binary(self):
        with self.assertRaises(ValueError):
            self.identify(b"not an executable")

class PackageLayoutTests(unittest.TestCase):
    def test_packages_include_root_license(self):
        root = Path(__file__).resolve().parents[1]
        version = tomllib.loads((root / "app/Cargo.toml").read_text())["package"]["version"]
        with tempfile.TemporaryDirectory() as directory:
            dest = Path(directory)
            for platform in ("linux-x64", "windows-x64"):
                body = bytearray(70)
                if platform.startswith("linux"):
                    body[:6] = b"\x7fELF\x02\x01"
                    struct.pack_into("<H", body, 18, 62)
                else:
                    body[:2] = b"MZ"
                    struct.pack_into("<I", body, 60, 64)
                    body[64:68] = b"PE\0\0"
                    struct.pack_into("<H", body, 68, 0x8664)
                binary = dest / ("proxmox-desktop.exe" if platform.startswith("windows") else "proxmox-desktop")
                binary.write_bytes(body)
                subprocess.run([sys.executable, str(root / "installer/package.py"), platform, str(binary), str(dest)], check=True, capture_output=True)
                name = f"proxmox-desktop-{version}-{platform}"
                if platform.startswith("windows"):
                    with ZipFile(dest / f"{name}.zip") as archive:
                        self.assertEqual(archive.read(f"{name}/LICENSE"), (root / "LICENSE").read_bytes())
                        self.assertIn(f"{name}/{binary.name}", archive.namelist())
                else:
                    with tarfile.open(dest / f"{name}.tar.gz") as archive:
                        self.assertEqual(archive.extractfile(f"{name}/LICENSE").read(), (root / "LICENSE").read_bytes())
                        self.assertIn(f"{name}/{binary.name}", archive.getnames())
