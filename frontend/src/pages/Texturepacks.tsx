import { useState } from "react";
import { call, msg, type Pack } from "../api";
import { Card, Notice, ProfilePicker, useAsync } from "../ui";

const TEMPLATES = [["males-red-pvp", "Males Red PvP"], ["males-blue-pvp", "Males Blue PvP"]];

export function Texturepacks() {
  const packs = useAsync(() => call<Pack[]>("packs_list"), []);
  const [name, setName] = useState(""); const [version, setVersion] = useState("1.8.9");
  const [profile, setProfile] = useState(""); const [dest, setDest] = useState("");
  const [err, setErr] = useState(""); const [ok, setOk] = useState("");
  const run = async (f: () => Promise<unknown>, done: string) => { setErr(""); setOk(""); try { await f(); setOk(done); packs.reload(); } catch (e) { setErr(msg(e)); } };
  return (
    <>
      <h2>Texturepacks</h2>
      {err && <Notice kind="error">{err}</Notice>}{ok && <Notice kind="ok">{ok}</Notice>}
      <Card title="Neues Pack">
        <div className="row"><input placeholder="Name, z. B. Males 16x PvP" value={name} onChange={(e) => setName(e.target.value)} />
          <input style={{ width: 90 }} value={version} onChange={(e) => setVersion(e.target.value)} />
          <button onClick={() => run(() => call("pack_create", { name, mcVersion: version }), "Leeres Pack erstellt.")}>Leer erstellen</button></div>
        <div className="row">{TEMPLATES.map(([t, label]) => (
          <button key={t} className="ghost" onClick={() => run(async () => { const r = await call<{ skipped: string[] }>("pack_from_template", { template: t, name: name || label, mcVersion: version }); if (r.skipped.length) setOk(`Vorlage angelegt. In ${version} nicht vorhanden: ${r.skipped.join(", ")}`); }, "Vorlage angelegt.")}>Vorlage: {label}</button>))}</div>
      </Card>
      <Card title="Deine Packs">
        <div className="row"><span>Profil für „Zuweisen“:</span><ProfilePicker value={profile} onChange={setProfile} /></div>
        <div className="row"><input style={{ flex: 1 }} placeholder="Export-Ziel, z. B. C:\Users\Du\Desktop\pack.zip" value={dest} onChange={(e) => setDest(e.target.value)} /></div>
        {packs.data?.length === 0 && <p>Noch keine Packs.</p>}
        {packs.data?.map((p) => (
          <div className="row" key={p.slug}>
            <b>{p.name}</b><span className="muted">{p.mcVersion} · pack_format {p.packFormat}{p.formatVerified ? "" : " (ungeprüft)"}{p.license ? ` · Lizenz: ${p.license}` : ""}</span>
            <button className="ghost" disabled={!profile} onClick={() => run(() => call("pack_assign", { profile, slugs: [p.slug] }), "Pack dem Profil zugewiesen (wird beim Start geladen).")}>Zuweisen</button>
            <button className="ghost" disabled={!dest} onClick={() => run(() => call("pack_export", { slug: p.slug, dest }), `Exportiert nach ${dest}`)}>Exportieren</button>
          </div>
        ))}
      </Card>
    </>
  );
}
