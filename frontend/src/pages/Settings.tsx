import { useState } from "react";
import { Card } from "../ui";

export function Settings() {
  const [accent, setAccent] = useState(() => { try { return localStorage.getItem("males.accent") || "#e5484d"; } catch { return "#e5484d"; } });
  function apply(c: string) { setAccent(c); document.documentElement.style.setProperty("--accent", c); try { localStorage.setItem("males.accent", c); } catch { /* egal */ } }
  return (
    <>
      <h2>Settings</h2>
      <Card title="Theme"><label className="row">Akzentfarbe <input type="color" value={accent} onChange={(e) => apply(e.target.value)} /></label></Card>
      <Card title="Konfiguration">
        <p className="muted">Azure-Client-ID für den Microsoft-Login: Datei <code>config/ms_client_id.txt</code> im Males-Datenordner. CurseForge-API-Key: <code>config/curseforge.key</code>. Beides wird nie im Quellcode abgelegt.</p>
      </Card>
    </>
  );
}
