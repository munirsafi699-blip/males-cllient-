import { useState } from "react";
import { call, msg } from "../api";
import { Card, Notice, ProfilePicker, useAsync } from "../ui";

type S = { ramMinMb: number; ramMaxMb: number; preset: string };
const PRESETS: [string, string, string][] = [["low_end", "Low-End-PC", "0,5–2 GB RAM"], ["balanced", "Balanced", "1–4 GB RAM, G1GC"], ["high", "High Performance", "2–8 GB RAM, G1GC mit kurzen Pausen"]];

export function Performance() {
  const [id, setId] = useState("");
  const s = useAsync(() => (id ? call<S>("settings_get", { id }) : Promise.resolve(null)), [id]);
  const [err, setErr] = useState("");
  return (
    <>
      <h2>Performance</h2>
      <ProfilePicker value={id} onChange={setId} />
      {err && <Notice kind="error">{err}</Notice>}
      <Card title="Voreinstellungen (nur für dieses Profil, nichts an Windows)">
        {s.data && <p>Aktuell: <b>{s.data.preset}</b> · {s.data.ramMinMb}–{s.data.ramMaxMb} MB</p>}
        {PRESETS.map(([k, l, d]) => (
          <div className="row" key={k}><b>{l}</b><span className="muted">{d}</span>
            <button disabled={!id} onClick={async () => { setErr(""); try { await call("settings_preset", { id, preset: k }); s.reload(); } catch (e) { setErr(msg(e)); } }}>Anwenden</button></div>
        ))}
        <p className="muted">FPS-Anzeige, Mod-Empfehlungen und Fehleranalyse sind noch nicht implementiert.</p>
      </Card>
    </>
  );
}
