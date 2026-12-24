#!/usr/bin/env python3
"""Prüft exportierte Packs mit Pythons zipfile (unabhängig vom eigenen ZIP-Code).
Aufruf: python3 -I tools/verify_export.py <ordner mit .zip-Dateien>"""
import json, struct, sys, zipfile, zlib, os

def check_png(data):
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "PNG-Signatur"
    pos = 8
    while pos < len(data):
        l = struct.unpack(">I", data[pos:pos+4])[0]
        t = data[pos+4:pos+8]
        crc = struct.unpack(">I", data[pos+8+l:pos+12+l])[0]
        assert zlib.crc32(t + data[pos+8:pos+8+l]) & 0xFFFFFFFF == crc, "PNG-CRC"
        pos += 12 + l
    return True

ok = True
for f in sorted(os.listdir(sys.argv[1])):
    if not f.endswith(".zip"):
        continue
    with zipfile.ZipFile(os.path.join(sys.argv[1], f)) as z:
        assert z.testzip() is None, "ZIP-CRC"
        names = z.namelist()
        assert names[0] == "pack.mcmeta", f"{f}: pack.mcmeta nicht zuerst: {names[:3]}"
        meta = json.loads(z.read("pack.mcmeta"))
        assert isinstance(meta["pack"]["pack_format"], int)
        assert "males-studio.json" not in names
        pngs = [n for n in names if n.endswith(".png")]
        for n in pngs:
            check_png(z.read(n))
        print(f"{f}: OK pack_format={meta['pack']['pack_format']}, {len(pngs)} PNGs, Pfade z. B. {pngs[0]}")
