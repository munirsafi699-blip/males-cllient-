# MALES CLIENT – Ehrlicher Stand nach Phase 1–4

## Update 25.12.2026: Es gibt jetzt einen gebauten Installer
GitHub Actions (Windows) baut aus diesem Stand erfolgreich: Rust-Kern-Tests grün, TypeScript-Typprüfung grün, Tauri-App kompiliert, NSIS-Installer entsteht (Artifact `MalesClient-Installer`).
Damit sind "nie gebaut/nie kompiliert" in den Tabellen unten **überholt** für Kompilierung und Typen. **Weiterhin ungetestet:** das Starten der App, jede Oberfläche, Login, Download, Minecraft-Start, Modrinth, Pack-Export in der App, alles gegen echte Server und gegen ein echtes Minecraft.

Legende: ✅ getestet · 🟡 Code vorhanden, aber nie ausgeführt/gebaut · ⬜ nicht gebaut

**Wichtig vorab:** Es wurde in dieser Umgebung nie ein echtes Minecraft gestartet, nie eine echte Server-API angesprochen und nie die Tauri-App gebaut (kein Zugriff auf crates.io/npm/Mojang). "✅" heißt: Die Logik besteht Tests mit selbst nachgebauten Testdaten, nicht, dass sie gegen die echte Welt bewiesen ist.

## Was getestet wurde
- Rust-Kern `launcher/core`: **69 Tests bestanden** (`cargo test --offline`).
- Java-Kern `ingame/core`: **31 Tests bestanden** (`javac` + `CoreTests`).
- Export-ZIPs: mit Pythons `zipfile` unabhängig geprüft (`tools/verify_export.py`): ZIP-CRC, `pack.mcmeta` zuerst, alle PNG-CRCs gültig.
- Frontend: nur **Syntax** geprüft (TypeScript-Transpiler). Typen, Build und Aussehen sind ungeprüft.

## Phase 1 – Grundlagen
| Punkt | Stand |
|---|---|
| Projektstruktur, Technologiewahl | ✅ (`ARCHITECTURE.md`) |
| Dateisystem, atomares Speichern, Autosave jeder Änderung | ✅ |
| Backup / Snapshot / Wiederherstellung im Kern | ✅ — ⬜ kein Bedienelement für "Wiederherstellen" |
| 10 Seiten der Oberfläche | 🟡 geschrieben. **Cosmetics und Friends sind bewusst leer** (Phase 6). Nie gebaut, nie angesehen |
| Animationen, eigene Icons, Profilbilder | ⬜ nur ein Einblend-Effekt und Akzentfarbe; Navigation nutzt Zeichen statt Icons; Profilbild-Feld existiert im Datenmodell ohne Oberfläche |
| Microsoft-Login: Anfragen/Antworten/Besitzprüfung/Kontenverwaltung | ✅ gegen **nachgebaute** Antworten |
| Microsoft-Login: echte HTTP-Kette + Windows Credential Manager | 🟡 braucht deine Azure-App (`docs/AUTH_SETUP.md`) und Freischaltung durch Mojang |

## Phase 2 – Launcher
| Punkt | Stand |
|---|---|
| Versions-JSON alt+neu, Regeln, Bibliotheken, Natives, Classpath, Argumente | ✅ gegen nachgebaute 1.8.9-/1.21-Fixtures |
| Downloads mit SHA-1-Prüfung, Assets, Java-Erkennung und -Prüfung | ✅ |
| Fabric-Profil zusammenführen (`inheritsFrom`) | ✅ Logik — 🟡 Abruf von `meta.fabricmc.net` (URL-Format aus dem Gedächtnis, ungeprüft) |
| Forge, NeoForge, Quilt | ⬜ der Start meldet dafür eine klare Fehlermeldung |
| Eigentlicher Spielstart | 🟡 geschrieben, **nie ausgeführt** |
| Profile (isoliert, duplizieren, löschen mit Backup) | ✅ |

## Phase 3 – Mods
| Punkt | Stand |
|---|---|
| Modrinth: suchen, installieren mit Pflicht-Abhängigkeiten, Konflikte, Hash-Prüfung mit Rollback, aktivieren/deaktivieren, entfernen, verwaiste Abhängigkeiten | ✅ gegen nachgebaute API-Antworten — echte Modrinth-API ungetestet |
| Update-Prüfung | ✅ Logik — ⬜ kein Bedienelement |
| CurseForge | Parser ✅ — ⬜ Installation nicht angebunden |
| Mod-Version wählen | ⬜ es wird immer die neueste kompatible genommen |
| Eigene Mods importieren/zuordnen | ✅ Kern — ⬜ Oberfläche; `mods-dev/` ist nur eine Beschreibung, kein Mod-Gerüst |

## Phase 4 – Texturepacks und Studio
| Punkt | Stand |
|---|---|
| Pack anlegen, umbenennen, duplizieren, löschen (mit Backup), exportieren | ✅ Kern — 🟡 Oberfläche bietet nur Anlegen, Vorlage, Zuweisen, Exportieren |
| Export = echtes Resource Pack (ZIP, `pack.mcmeta` im Root, Version-passendes `pack_format`) | ✅ formal geprüft — **nie in Minecraft geladen**; `pack_format` ab 1.21.9 als ungeprüft markiert |
| Katalog (7 Kategorien, 127 Pfade, versionsabhängig) | ✅ intern konsistent — **Pfade stammen aus dem Gedächtnis**, 32 sind zusätzlich als `unverified` markiert. Gegen echte Jars prüfen: `python3 tools/verify_catalog.py <client.jar> <version>` |
| PNG importieren mit Prüfung (Signatur, CRC, Größe, quadratisch, Zweierpotenz) | ✅ |
| Fremd-Packs importieren (ZIP, Herkunft + Lizenz gespeichert, Zip-Slip-Schutz) | ✅ Kern — ⬜ Oberfläche; keine Bibliothek, es wird nichts Fremdes mitgeliefert |
| Originale Males-Vorlagen | ✅ 2 Stück (Red/Blue PvP) mit 6 Schwertern + 3 Items, selbst gezeichnet. ⬜ Bedwars/Skywars/Crystal/UHC/FPS-Vorlagen |
| Texturen zuschneiden, Farbeditor für Schilde, mehrere Designs je Item | ⬜ |
| 2D-Vorschau | 🟡 zeigt nur die gerade importierte Datei, nicht gespeicherte Texturen |
| 3D-Vorschau | ⬜ |
| **Ingame-Studio auf Taste K** | ⬜ Der versionsunabhängige Java-Kern (Katalog, Pfade, Import, konfigurierbare Tasten mit Konfliktprüfung) ✅. Die Minecraft-Bildschirme und Tasten-Anbindung fehlen komplett: `docs/INGAME_ADAPTERS.md` |
| Mit Freunden teilen | ⬜ (Phase 6) |

## Nicht begonnen
Phase 5 (HUD-Editor, Mod-Menü, Performance-Anzeigen), Phase 6 (Cosmetics, Freunde, Backend), Phase 7 (Installer-Feinschliff, Updater, Signierung).
