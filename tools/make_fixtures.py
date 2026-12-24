#!/usr/bin/env python3
"""Erzeugt die ZIP-Testdateien für launcher/core/tests/fixtures (deflate-komprimiert und ein Zip-Slip-Angriff).

Ausführen:  python3 -I tools/make_fixtures.py
"""
import os
import zipfile

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "launcher", "core", "tests", "fixtures")
os.makedirs(out, exist_ok=True)

with zipfile.ZipFile(os.path.join(out, "deflate.zip"), "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("pack.mcmeta", '{"pack":{"pack_format":1,"description":"deflate"}}')
    z.writestr("assets/minecraft/textures/items/big.bin", bytes((i * 7) % 251 if i else 0 for i in range(200_000)))
    z.writestr("text.txt", ("Hallo Welt – äöü " * 500).encode("utf-8"))

with zipfile.ZipFile(os.path.join(out, "zipslip.zip"), "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("pack.mcmeta", "{}")
    z.writestr("../../evil.txt", "boese")
