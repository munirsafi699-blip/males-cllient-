import { useState } from "react";
import { call, msg, type Profile } from "../api";
import { Card, Notice, useAsync } from "../ui";

export function Profiles() {
  const list = useAsync(() => call<Profile[]>("profiles_list"), []);
  const [name, setName] = useState("");
  const [version, setVersion] = useState("1.21.1");
  const [loader, setLoader] = useState("fabric");
  const [err, setErr] = useState(""); const [ok, setOk] = useState("");
  const run = async (f: () => Promise<unknown>, done: string) => { setErr(""); setOk(""); try { await f(); setOk(done); list.reload(); } catch (e) { setErr(msg(e)); } };
  return (
    <>
      <h2>Profiles</h2>
      {err && <Notice kind="error">{err}</Notice>}{ok && <Notice kind="ok">{ok}</Notice>}
      <Card title="Neues Profil">
        <div className="row">
          <input placeholder="Name, z. B. Males PvP" value={name} onChange={(e) => setName(e.target.value)} />
          <input style={{ width: 90 }} value={version} onChange={(e) => setVersion(e.target.value)} />
          <select value={loader} onChange={(e) => setLoader(e.target.value)}>
            {["vanilla", "fabric", "forge", "neoforge", "quilt"].map((l) => <option key={l}>{l}</option>)}
          </select>
          <button onClick={() => run(() => call("profile_create", { name, mcVersion: version, loader }), "Profil erstellt und gespeichert.")}>Erstellen</button>
        </div>
      </Card>
      <Card title="Deine Profile">
        {list.error && <Notice kind="error">{list.error}</Notice>}
        {list.data?.length === 0 && <p>Noch keine Profile.</p>}
        {list.data?.map((p) => (
          <div className="row" key={p.id}>
            <b>{p.name}</b><span className="muted">{p.mcVersion} · {p.loader}</span>
            <button className="ghost" onClick={() => run(() => call("profile_duplicate", { id: p.id, name: `${p.name} Kopie` }), "Profil dupliziert.")}>Duplizieren</button>
            <button className="ghost" onClick={() => run(() => call("profile_backup", { id: p.id }), "Backup angelegt.")}>Backup</button>
            <button className="danger" onClick={() => { if (confirm(`„${p.name}“ löschen? Ein Backup der Einstellungen wird vorher angelegt.`)) run(() => call("profile_delete", { id: p.id }), "Profil gelöscht."); }}>Löschen</button>
          </div>
        ))}
      </Card>
    </>
  );
}
