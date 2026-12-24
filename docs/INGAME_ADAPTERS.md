# Ingame-Adapter (Studio auf K, HUD, Mod-Menü) – OFFEN
Fertig und getestet ist `ingame/core` (reines Java, ohne Minecraft): `Catalog`, `PackWorkspace`, `Png`, `KeyConfig`.
Es gibt bewusst **keinen** Adapter-Code, weil er gegen Minecraft-Klassen (Mappings) geschrieben werden muss, die hier nicht zugänglich waren; Raten würde erfundene Schnittstellen erzeugen.

Je Zielversion/Loader ist ein Adapter nötig (Start: 1.8.9 Forge, 1.21.x Fabric):
1. Taste registrieren (Standard K, aus `KeyConfig`), beim Drücken einen eigenen Bildschirm öffnen, ohne die Welt zu verlassen.
2. Bildschirm: Kategorien (`Catalog.inCategory`), Slots, Mausbedienung, Zeichnen der Pack-Texturen.
3. Texturen über `PackWorkspace.importTexture` schreiben, danach Resource-Reload auslösen.
4. Das aktive Pack ermitteln: Launcher setzt `-Dmales.profile=<id>`; Packs liegen unter `<game>/resourcepacks/males-<slug>`.
5. 3D-Vorschau über den Item-Renderer der jeweiligen Version.
Bauen: Gradle-Multiprojekt mit Loom (Fabric) bzw. ForgeGradle (1.8.9); beide laden Minecraft-Mappings aus dem Netz.
