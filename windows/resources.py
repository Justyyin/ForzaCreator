#!/usr/bin/env python3
"""Makes torqsmith.res: the icon, the version and the manifest of the Windows program.

Run it on a Mac after the icon or the version changed: python3 windows/resources.py
"""
import re
import struct
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ICON = HERE.parent / "core/viewer/assets/icon.png"
VERSION = re.search(r'^version = "(\d+)\.(\d+)\.(\d+)"', (HERE.parent / "Cargo.toml").read_text(), re.M).groups()

MANIFEST = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Torqsmith" version="%s.0"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
  </windowsSettings></application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>
""" % ".".join(VERSION)


def pad(data, to=4):
    return data + b"\0" * (-len(data) % to)


def resource(kind, name, data, language=0x409, flags=0x1030):
    head = struct.pack("<HHHH", 0xFFFF, kind, 0xFFFF, name) + struct.pack("<IHHII", 0, flags, language, 0, 0)
    return pad(struct.pack("<II", len(data), len(head) + 8) + head + data)


def block(key, value=b"", children=b"", text=False):
    """One block of the version: length, length of the value, kind, key, value, children"""
    head = pad(b"\0" * 6 + (key + "\0").encode("utf-16le"))
    size = len(value) // 2 if text else len(value)
    body = head + value
    if children:
        body = pad(body) + children
    return struct.pack("<HHH", len(body), size, int(text)) + body[6:]


def version():
    major, minor, patch = map(int, VERSION)
    high, low = major << 16 | minor, patch << 16
    fixed = struct.pack("<13I", 0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0)
    texts = {"FileDescription": "Torqsmith", "FileVersion": ".".join(VERSION), "InternalName": "Torqsmith", "LegalCopyright": "Justin", "OriginalFilename": "Torqsmith.exe", "ProductName": "Torqsmith", "ProductVersion": ".".join(VERSION)}
    strings = b"".join(pad(block(k, (v + "\0").encode("utf-16le"), text=True)) for k, v in texts.items())
    table = block("StringFileInfo", children=block("040904B0", children=strings, text=True), text=True)
    names = block("VarFileInfo", children=block("Translation", struct.pack("<HH", 0x409, 1200)), text=True)
    return block("VS_VERSION_INFO", fixed, pad(table) + names)


out = resource(0, 0, b"", 0, 0)
group = b""
sizes = (16, 24, 32, 48, 64, 128, 256)
with tempfile.TemporaryDirectory() as folder:
    for number, size in enumerate(sizes, 1):
        png = Path(folder) / f"{size}.png"
        subprocess.run(["sips", "-z", str(size), str(size), str(ICON), "--out", str(png)], check=True, capture_output=True)
        data = png.read_bytes()
        out += resource(3, number, data)
        group += struct.pack("<BBBBHHIH", size % 256, size % 256, 0, 0, 1, 32, len(data), number)
out += resource(14, 1, struct.pack("<HHH", 0, 1, len(sizes)) + group)
out += resource(16, 1, version())
out += resource(24, 1, MANIFEST.encode(), flags=0x30)
(HERE / "torqsmith.res").write_bytes(out)
print(f"torqsmith.res, {len(out)} bytes")
