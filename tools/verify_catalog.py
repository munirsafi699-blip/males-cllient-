#!/usr/bin/env python3
"""Prüft shared/catalog.tsv gegen ein ECHTES Minecraft-Client-Jar.

Aufruf:  python3 -I tools/verify_catalog.py <client.jar> <minecraft-version>
Das Jar liegt nach dem ersten Start unter %APPDATA%/MalesClient/minecraft/versions/<version>/<version>.jar.
Ausgabe: je Eintrag OK / FEHLT. Einträge mit status=ok, die FEHLEN, sind Fehler im Katalog und müssen
in tools/gen_catalog.py korrigiert werden. Exit-Code 1, wenn so ein Fehler gefunden wurde.
"""
import sys, zipfile, os

def vtuple(s): return tuple(int(x) for x in s.split("."))
def cmp(a, b):
    n = max(len(a), len(b)); a = a + (0,) * (n - len(a)); b = b + (0,) * (n - len(b)); return (a > b) - (a < b)

jar, version = sys.argv[1], sys.argv[2]
v = vtuple(version)
flat = cmp(v, vtuple("1.13")) >= 0
catalog = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "shared", "catalog.tsv")
names = set(zipfile.ZipFile(jar).namelist())
bad = 0
for line in open(catalog, encoding="utf-8"):
    if not line.strip() or line.startswith("#"):
        continue
    id_, cat, label, since, until, status, tmpl = line.rstrip("\n").split("\t")
    if cmp(v, vtuple(since)) < 0 or (until and cmp(v, vtuple(until)) >= 0):
        continue
    path = "assets/minecraft/textures/" + tmpl.replace("{item}", "item" if flat else "items").replace("{block}", "block" if flat else "blocks")
    found = path in names
    flag = "OK   " if found else "FEHLT"
    note = ""
    if not found and status == "ok":
        note = "  <-- Katalogfehler (war als geprüft markiert)"; bad += 1
    elif found and status != "ok":
        note = "  (kann auf status=ok gesetzt werden)"
    print(f"{flag} {id_:28} {path}{note}")
sys.exit(1 if bad else 0)
