import struct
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
