# Microsoft-Login einrichten (einmalig, nur du kannst das)
1. Im Azure-Portal eine App registrieren: Kontotypen "Nur persönliche Microsoft-Konten", Plattform "Mobil-/Desktopanwendung", **Öffentliche Clientflows zulassen = Ja**.
2. Die **Anwendungs-(Client-)ID** in die Datei `%APPDATA%\MalesClient\config\ms_client_id.txt` schreiben.
3. Die App für die Minecraft-Services-API freischalten lassen (Mojang/Microsoft verlangen dafür einen Antrag; ohne Freischaltung lehnt `login_with_xbox` ab). Aktuelles Verfahren bitte in der offiziellen Mojang-Dokumentation nachlesen.
4. Optional CurseForge: API-Key beantragen und in `config\curseforge.key` ablegen.
Es werden nie Passwörter gespeichert; das Refresh-Token liegt im Windows Credential Manager.
