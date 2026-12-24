# Bauen auf deinem Windows-PC
Voraussetzungen: Rust (rustup), Node.js 20+, JDK 21, Microsoft C++ Build Tools, WebView2 (in Win 10/11 enthalten).

1. Tests des Kerns (ohne Internet möglich):  `cd launcher\core && cargo test`
2. Java-Kern:  `cd ingame\core && javac -d out (Get-ChildItem -Recurse src -Filter *.java).FullName && java -cp out club.males.core.CoreTests ..\..\shared\catalog.tsv`
3. (erledigt) `src-tauri` ist im Workspace eingetragen.
4. (erledigt) Platzhalter-Icon `icons/icon.ico` liegt bei; später durch das echte Logo ersetzen.
5. Frontend: `cd frontend && npm install && npm run typecheck`
6. App: `cd launcher\src-tauri && cargo install tauri-cli --version "^2" && cargo tauri dev`  bzw. `cargo tauri build` für den NSIS-Installer.
Erwarte beim ersten Übersetzen Fehler in `src-tauri/src/main.rs` und im TypeScript: beides wurde nie kompiliert.

## Ohne Rust auf dem eigenen PC: Bau in GitHub
Projekt in ein GitHub-Repository hochladen → Reiter "Actions" → "Males Client Installer bauen" → "Run workflow". Danach unter "Artifacts" die `MalesClient-Installer` herunterladen (darin liegt die `.exe`).
