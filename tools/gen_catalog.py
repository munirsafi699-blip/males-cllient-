#!/usr/bin/env python3
"""Erzeugt shared/catalog.tsv, die einzige Quelle der Wahrheit für das Males Texture Studio.

Spalten (Tab-getrennt):
  id        stabile ID, pro Version eindeutig (gleiche ID darf in verschiedenen Versionsbereichen vorkommen)
  category  swords | weapons | shields | armor | pvp_items | effects | gui
  label     Anzeigename
  since     erste Minecraft-Version, in der dieser Pfad gilt (inklusive)
  until     erste Version, in der er NICHT mehr gilt (exklusiv, leer = offen)
  status    ok | unverified   (unverified = Pfad aus dem Gedächtnis, muss mit CatalogVerifier geprüft werden)
  template  Pfad relativ zu assets/minecraft/textures/ ; {item} und {block} werden je nach Version ersetzt
            ({item} = items bis 1.12.2, item ab 1.13; {block} analog)

Ausführen:  python3 tools/gen_catalog.py > shared/catalog.tsv
"""
import sys

rows = []


def add(id_, cat, label, since, until, status, tmpl):
    rows.append((id_, cat, label, since, until, status, tmpl))


# --- Materialien: Namen ändern sich mit dem Flattening (1.13) -------------------------
# (id, label, alt(<=1.12), neu(>=1.13), seit)
MATS = [
    ("wooden", "Wooden", "wood", "wooden", "1.8"),
    ("stone", "Stone", "stone", "stone", "1.8"),
    ("iron", "Iron", "iron", "iron", "1.8"),
    ("gold", "Gold", "gold", "golden", "1.8"),
    ("diamond", "Diamond", "diamond", "diamond", "1.8"),
    ("netherite", "Netherite", "netherite", "netherite", "1.16"),
]


def tool_rows(kind, cat):
    for mid, label, old, new, since in MATS:
        if mid == "netherite":
            add(f"{mid}_{kind}", cat, f"{label} {kind.title()}", since, "", "ok", f"{{item}}/netherite_{kind}.png")
            continue
        add(f"{mid}_{kind}", cat, f"{label} {kind.title()}", since, "1.13", "ok", f"{{item}}/{old}_{kind}.png")
        add(f"{mid}_{kind}", cat, f"{label} {kind.title()}", "1.13", "", "ok", f"{{item}}/{new}_{kind}.png")


tool_rows("sword", "swords")
tool_rows("axe", "weapons")

# --- Waffen ---------------------------------------------------------------------------
add("bow", "weapons", "Bow", "1.8", "", "ok", "{item}/bow_standby.png")
for i in range(3):
    add(f"bow_pulling_{i}", "weapons", f"Bow (Spannen {i})", "1.8", "", "ok", f"{{item}}/bow_pulling_{i}.png")
add("crossbow", "weapons", "Crossbow", "1.14", "", "unverified", "{item}/crossbow_standby.png")
add("trident", "weapons", "Trident", "1.13", "", "unverified", "{item}/trident.png")
add("mace", "weapons", "Mace", "1.21", "", "unverified", "{item}/mace.png")

# --- Schilde (Entity-Textur, Item hat kein 2D-Icon) -------------------------------------
add("shield_base", "shields", "Schild (ohne Banner)", "1.9", "", "unverified", "entity/shield_base_nopattern.png")
add("shield_pattern", "shields", "Schild (Banner-Basis)", "1.9", "", "unverified", "entity/shield_base.png")

# --- Rüstung: Icons ------------------------------------------------------------------------
ARMOR = [
    ("leather", "Leather", "leather", "leather", "1.8"),
    ("chainmail", "Chainmail", "chainmail", "chainmail", "1.8"),
    ("iron", "Iron", "iron", "iron", "1.8"),
    ("gold", "Gold", "gold", "golden", "1.8"),
    ("diamond", "Diamond", "diamond", "diamond", "1.8"),
    ("netherite", "Netherite", "netherite", "netherite", "1.16"),
]
PIECES = ["helmet", "chestplate", "leggings", "boots"]
for mid, label, old, new, since in ARMOR:
    for p in PIECES:
        if old == new:
            add(f"{mid}_{p}", "armor", f"{label} {p.title()}", since, "", "ok", f"{{item}}/{new}_{p}.png")
        else:
            add(f"{mid}_{p}", "armor", f"{label} {p.title()}", since, "1.13", "ok", f"{{item}}/{old}_{p}.png")
            add(f"{mid}_{p}", "armor", f"{label} {p.title()}", "1.13", "", "ok", f"{{item}}/{new}_{p}.png")

# --- Rüstung: getragenes Modell (ab 1.21.2 neuer Speicherort) --------------------------------
for mid, label, old, new, since in ARMOR:
    for layer, newdir in ((1, "humanoid"), (2, "humanoid_leggings")):
        what = "Körper/Helm/Schuhe" if layer == 1 else "Hose"
        add(f"{mid}_worn_{layer}", "armor", f"{label} getragen ({what})", since, "1.21.2", "ok",
            f"models/armor/{mid}_layer_{layer}.png")
        add(f"{mid}_worn_{layer}", "armor", f"{label} getragen ({what})", "1.21.2", "", "unverified",
            f"entity/equipment/{newdir}/{mid}.png")

# --- Weitere PvP-Items ------------------------------------------------------------------------
add("golden_apple", "pvp_items", "Golden Apple", "1.8", "", "ok", "{item}/apple_golden.png")  # <=1.12
rows[-1] = ("golden_apple", "pvp_items", "Golden Apple", "1.8", "1.13", "ok", "{item}/apple_golden.png")
add("golden_apple", "pvp_items", "Golden Apple", "1.13", "", "ok", "{item}/golden_apple.png")
add("enchanted_golden_apple", "pvp_items", "Enchanted Golden Apple", "1.13", "", "ok", "{item}/enchanted_golden_apple.png")
add("ender_pearl", "pvp_items", "Ender Pearl", "1.8", "", "ok", "{item}/ender_pearl.png")
add("fishing_rod", "pvp_items", "Fishing Rod", "1.8", "1.13", "ok", "{item}/fishing_rod_uncast.png")
add("fishing_rod", "pvp_items", "Fishing Rod", "1.13", "", "unverified", "{item}/fishing_rod.png")
add("fishing_rod_cast", "pvp_items", "Fishing Rod (ausgeworfen)", "1.8", "", "ok", "{item}/fishing_rod_cast.png")
add("snowball", "pvp_items", "Snowball", "1.8", "", "ok", "{item}/snowball.png")
add("egg", "pvp_items", "Egg", "1.8", "", "ok", "{item}/egg.png")
add("arrow", "pvp_items", "Arrow", "1.8", "", "ok", "{item}/arrow.png")
add("totem", "pvp_items", "Totem of Undying", "1.11", "1.13", "unverified", "{item}/totem.png")
add("totem", "pvp_items", "Totem of Undying", "1.13", "", "ok", "{item}/totem_of_undying.png")
add("potion", "pvp_items", "Potion", "1.8", "1.13", "ok", "{item}/potion_bottle_drinkable.png")
add("potion", "pvp_items", "Potion", "1.13", "", "ok", "{item}/potion.png")
add("splash_potion", "pvp_items", "Splash Potion", "1.8", "1.13", "ok", "{item}/potion_bottle_splash.png")
add("splash_potion", "pvp_items", "Splash Potion", "1.13", "", "ok", "{item}/splash_potion.png")
add("potion_overlay", "pvp_items", "Potion (Farb-Overlay)", "1.8", "", "ok", "{item}/potion_overlay.png")
add("obsidian", "pvp_items", "Obsidian", "1.8", "", "ok", "{block}/obsidian.png")
add("cobblestone", "pvp_items", "Cobblestone", "1.8", "", "ok", "{block}/cobblestone.png")
add("end_stone", "pvp_items", "End Stone", "1.8", "", "ok", "{block}/end_stone.png")
add("glass", "pvp_items", "Glass", "1.8", "", "ok", "{block}/glass.png")
add("tnt_side", "pvp_items", "TNT (Seite)", "1.8", "", "ok", "{block}/tnt_side.png")
add("tnt_top", "pvp_items", "TNT (oben)", "1.8", "", "ok", "{block}/tnt_top.png")
add("oak_planks", "pvp_items", "Oak Planks", "1.8", "1.13", "ok", "{block}/planks_oak.png")
add("oak_planks", "pvp_items", "Oak Planks", "1.13", "", "ok", "{block}/oak_planks.png")
add("white_wool", "pvp_items", "White Wool", "1.8", "1.13", "ok", "{block}/wool_colored_white.png")
add("white_wool", "pvp_items", "White Wool", "1.13", "", "ok", "{block}/white_wool.png")

# --- Effekte und Partikel (alle ungeprüft: Partikel-Dateien haben sich oft geändert) -------------
add("particle_sheet", "effects", "Partikel-Sheet (Crit, Rauch, Feuer, Verzauberung …)", "1.8", "1.13", "ok", "particle/particles.png")
add("particle_crit", "effects", "Critical-Hit-Partikel", "1.13", "", "unverified", "particle/critical_hit.png")
add("particle_flame", "effects", "Feuer-Partikel", "1.13", "", "unverified", "particle/flame.png")
add("particle_enchanted_hit", "effects", "Verzauberter Treffer", "1.13", "", "unverified", "particle/enchanted_hit.png")
add("particle_glint", "effects", "Verzauberungs-Glitzern", "1.13", "", "unverified", "particle/glint.png")
add("particle_explosion", "effects", "Explosion (Frame 0)", "1.13", "", "unverified", "particle/explosion_0.png")
add("particle_splash", "effects", "Wasser-Splash (Frame 0)", "1.13", "", "unverified", "particle/splash_0.png")
add("enchant_glint_item", "effects", "Verzauberungs-Glint (Item)", "1.8", "", "unverified", "misc/enchanted_item_glint.png")

# --- GUI / HUD ----------------------------------------------------------------------------------
add("gui_widgets", "gui", "Hotbar + Widgets (Sheet)", "1.8", "1.20.2", "ok", "gui/widgets.png")
add("gui_icons", "gui", "Herzen, Hunger, Crosshair, XP (Sheet)", "1.8", "1.20.2", "ok", "gui/icons.png")
add("gui_inventory", "gui", "Inventar", "1.8", "", "ok", "gui/container/inventory.png")
add("gui_hotbar", "gui", "Hotbar", "1.20.2", "", "unverified", "gui/sprites/hud/hotbar.png")
add("gui_crosshair", "gui", "Crosshair", "1.20.2", "", "unverified", "gui/sprites/hud/crosshair.png")
add("gui_heart_full", "gui", "Herz (voll)", "1.20.2", "", "unverified", "gui/sprites/hud/heart/full.png")
add("gui_food_full", "gui", "Hunger (voll)", "1.20.2", "", "unverified", "gui/sprites/hud/food_full.png")
add("gui_xp_bg", "gui", "XP-Leiste (Hintergrund)", "1.20.2", "", "unverified", "gui/sprites/hud/experience_bar_background.png")
add("gui_xp_fg", "gui", "XP-Leiste (gefüllt)", "1.20.2", "", "unverified", "gui/sprites/hud/experience_bar_progress.png")

print("# GENERIERT von tools/gen_catalog.py. Nicht von Hand ändern.")
print("# id\tcategory\tlabel\tsince\tuntil\tstatus\ttemplate")
for r in rows:
    print("\t".join(r))
