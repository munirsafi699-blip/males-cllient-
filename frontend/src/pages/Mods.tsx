import { useState } from "react";
import { call, msg } from "../api";
import { Card, Notice, ProfilePicker, useAsync } from "../ui";

type Hit = { id: string; title: string; description: string; downloads: number };
type Installed = { projectId: string; name: string; versionNumber: string; enabled: boolean; explicit: boolean; source: string };

export function Mods() {
  const [id, setId] = useState("");
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<Hit[]>([]);
  const [err, setErr] = useState(""); const [ok, setOk] = useState("");
  const inst = useAsync(() => (id ? call<Installed[]>("mods_installed", { profile: id }) : Promise.resolve([])), [id]);
  const run = async (f: () => Promise<unknown>, done: string) => { setErr(""); setOk(""); try { await f(); setOk(done); inst.reload(); } catch (e) { setErr(msg(e)); } };
  return (
    <>
      <h2>Mods</h2>
      <ProfilePicker value={id} onChange={setId} />
      {err && <Notice kind="error">{err}</Notice>}{ok && <Notice kind="ok">{ok}</Notice>}
      <Card title="Auf Modrinth suchen">
        <div className="row"><input placeholder="Suchbegriff" value={q} onChange={(e) => setQ(e.target.value)} />
          <button disabled={!id} onClick={async () => { setErr(""); try { setHits(await call<Hit[]>("mods_search", { profile: id, query: q })); } catch (e) { setErr(msg(e)); } }}>Suchen</button></div>
        {hits.map((h) => (
          <div className="row" key={h.id}><div style={{ flex: 1 }}><b>{h.title}</b><div className="muted">{h.description}</div></div>
            <button onClick={() => run(() => call("mod_install", { profile: id, project: h.id }), `${h.title} installiert (inkl. Pflicht-Abhängigkeiten).`)}>Installieren</button></div>
        ))}
        <p className="muted">CurseForge: Such- und Datei-Parser sind im Kern vorhanden und getestet, die Installation darüber ist noch nicht angebunden.</p>
      </Card>
      <Card title="Installiert">
        {inst.data?.length === 0 && <p>Keine Mods in diesem Profil.</p>}
        {inst.data?.map((m) => (
          <div className="row" key={m.projectId}>
            <b>{m.name}</b><span className="muted">{m.versionNumber} · {m.explicit ? "gewählt" : "Abhängigkeit"} · {m.source}</span>
            <button className="ghost" onClick={() => run(() => call("mod_set_enabled", { profile: id, project: m.projectId, enabled: !m.enabled }), m.enabled ? "Deaktiviert." : "Aktiviert.")}>{m.enabled ? "Deaktivieren" : "Aktivieren"}</button>
            <button className="danger" onClick={() => run(() => call("mod_remove", { profile: id, project: m.projectId }), "Entfernt.")}>Entfernen</button>
          </div>
        ))}
      </Card>
    </>
  );
}
