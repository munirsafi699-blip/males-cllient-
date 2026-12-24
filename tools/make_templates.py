#!/usr/bin/env python3
"""Zeichnet die originalen Males-Texturepack-Vorlagen (16x16) selbst, ohne fremde Texturen.

Ausgabe: templates/<slug>/template.json + <catalog-id>.png
Ausführen: python3 -I tools/make_templates.py
"""
import json, os, struct, zlib

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "templates")


def png(pixels, w=16, h=16):
    raw = b"".join(b"\x00" + b"".join(bytes(pixels.get((x, y), (0, 0, 0, 0))) for x in range(w)) for y in range(h))
    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def sword(blade, edge, guard, grip):
    p = {}
    for i in range(4, 14):           # Klinge: Diagonale von unten links nach oben rechts
        x, y = i, 15 - i
        p[(x, y)] = blade
        if i > 4:
            p[(x - 1, y)] = edge      # dunklere Kante links unten
    p[(14, 1)] = edge
    # Parierstange: quer zur Klinge, also entlang der anderen Diagonale um (4, 11)
    for d in (-2, -1, 0, 1, 2):
        p[(4 + d, 11 + d)] = guard
    # Griff: weiter unten links
    for i in range(0, 3):
        p[(i, 15 - i)] = grip
    p[(3, 12)] = grip
    return p


def item_ball(main, shine, dark):
    p = {}
    cx = cy = 7.5
    for y in range(16):
        for x in range(16):
            d = ((x - cx) ** 2 + (y - cy) ** 2) ** 0.5
            if d <= 5.2:
                p[(x, y)] = main if d <= 4.2 else dark
    p[(5, 5)] = shine; p[(6, 5)] = shine; p[(5, 6)] = shine
    return p


THEMES = {
    "males-red-pvp": dict(name="Males Red PvP", blade=(235, 70, 70, 255), edge=(140, 25, 40, 255), guard=(240, 200, 90, 255), grip=(70, 40, 40, 255), ball=(220, 60, 60, 255)),
    "males-blue-pvp": dict(name="Males Blue PvP", blade=(80, 160, 245, 255), edge=(30, 70, 150, 255), guard=(230, 235, 250, 255), grip=(40, 50, 80, 255), ball=(70, 150, 240, 255)),
}
SWORDS = ["wooden_sword", "stone_sword", "iron_sword", "gold_sword", "diamond_sword", "netherite_sword"]
BALLS = ["ender_pearl", "snowball", "egg"]

for slug, t in THEMES.items():
    d = os.path.join(ROOT, slug)
    os.makedirs(d, exist_ok=True)
    ids = []
    for s in SWORDS:
        open(os.path.join(d, f"{s}.png"), "wb").write(png(sword(t["blade"], t["edge"], t["guard"], t["grip"])))
        ids.append(s)
    for b in BALLS:
        open(os.path.join(d, f"{b}.png"), "wb").write(png(item_ball(t["ball"], (255, 255, 255, 255), t["edge"])))
        ids.append(b)
    json.dump({"name": t["name"], "textures": ids, "author": "Males Client (original, selbst gezeichnet)", "license": "Teil von Males Client"}, open(os.path.join(d, "template.json"), "w"), indent=2)
    print(slug, len(ids), "Texturen")
