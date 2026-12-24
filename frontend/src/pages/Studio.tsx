import { useState } from "react";
import { call, msg, toHex, type Pack, type Slot } from "../api";
import { Card, Notice, useAsync } from "../ui";

const CATS: [string, string][] = [["swords", "Schwerter"], ["weapons", "Waffen"], ["shields", "Schilde"], ["armor", "Rüstung"], ["pvp_items", "PvP-Items"], ["effects", "Effekte & Partikel"], ["gui", "GUI & HUD"]];

export function Studio() {
  const packs = useAsync(() => call<Pack[]>("packs_list"), []);
  const [slug, setSlug] = useState(""); const [cat, setCat] = useState("swords");
  const slots = useAsync(() => (slug ? call<Slot[]>("pack_slots", { slug }) : Promise.resolve([])), [slug]);
  const [err, setErr] = useState(""); const [warn, setWarn] = useState<string[]>([]); const [ok, setOk] = useState("");
  const [preview, setPreview] = useState<Record<string, string>>({});

  async function upload(id: string, file: File) {
    setErr(""); setWarn([]); setOk("");
    try {
      const buf = await file.arrayBuffer();
      const r = await call<{ path: string; warnings: string[] }>("pack_import_texture", { slug, itemId: id, pngHex: toHex(buf) });
      setPreview((p) => ({ ...p, [id]: URL.createObjectURL(file) }));
      setWarn(r.warnings); setOk(`Gespeichert: ${r.path}`); slots.reload();
    } catch (e) { setErr(msg(e)); }
  }
  const shown = (slots.data ?? []).filter((s) => s.category === cat);
  return (
    <>
      <h2>Males Texture Studio</h2>
      <Notice kind="info">Diese Seite bearbeitet dieselben Pack-Ordner wie das Ingame-Studio (Taste K). Das Ingame-Menü selbst ist noch nicht gebaut (siehe docs/STATUS.md).</Notice>
      {err && <Notice kind="error">{err}</Notice>}{ok && <Notice kind="ok">{ok}</Notice>}
      {warn.map((w) => <Notice key={w} kind="info">{w}</Notice>)}
      <Card>
        <select value={slug} onChange={(e) => setSlug(e.target.value)}>
          <option value="">Pack wählen …</option>
          {packs.data?.map((p) => <option key={p.slug} value={p.slug}>{p.name} ({p.mcVersion})</option>)}
        </select>
        <div className="tabs">{CATS.map(([k, l]) => <button key={k} className={k === cat ? "tab on" : "tab"} onClick={() => setCat(k)}>{l}</button>)}</div>
        {!slug && <p>Wähle oder erstelle zuerst ein Pack unter „Texturepacks“.</p>}
        <div className="grid">
          {shown.map((s) => (
            <div className="slot" key={s.id}>
              <div className="thumb">{preview[s.id] ? <img alt="" src={preview[s.id]} style={{ imageRendering: "pixelated" }} /> : <span>{s.present ? "✓" : "–"}</span>}</div>
              <div><b>{s.label}</b><div className="muted">{s.present ? "eigene Textur" : "Standard"}{s.verified ? "" : " · Pfad ungeprüft"}</div></div>
              <label className="btn ghost">PNG importieren<input type="file" accept="image/png" hidden onChange={(e) => e.target.files?.[0] && upload(s.id, e.target.files[0])} /></label>
            </div>
          ))}
        </div>
      </Card>
    </>
  );
}
