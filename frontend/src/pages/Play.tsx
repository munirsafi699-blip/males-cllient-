import { useState } from "react";
import { call, msg } from "../api";
import { Card, Notice, ProfilePicker } from "../ui";

export function Play() {
  const [id, setId] = useState("");
  const [busy, setBusy] = useState(false);
  const [res, setRes] = useState<{ ok?: string; err?: string }>({});
  async function go() {
    setBusy(true); setRes({});
    try { const r = await call<{ log: string }>("launch_profile", { id }); setRes({ ok: `Minecraft wurde gestartet. Protokoll: ${r.log}` }); }
    catch (e) { setRes({ err: msg(e) }); }
    setBusy(false);
  }
  return (
    <>
      <h2>Play</h2>
      <Card>
        <ProfilePicker value={id} onChange={setId} />
        <button disabled={!id || busy} onClick={go}>{busy ? "Bereite vor … (erster Start lädt Dateien)" : "Spielen"}</button>
        {res.err && <Notice kind="error">{res.err}</Notice>}
        {res.ok && <Notice kind="ok">{res.ok}</Notice>}
        <p className="muted">Unterstützt: Vanilla und Fabric. Forge, NeoForge und Quilt sind im Launcher noch nicht angebunden.</p>
      </Card>
    </>
  );
}
