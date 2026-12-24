import { useState } from "react";
import { call, msg } from "../api";
import { Card, Notice, useAsync } from "../ui";

type Accounts = { active: string | null; accounts: { uuid: string; name: string }[] };
type Device = { deviceCode: string; userCode: string; url: string; interval: number; expiresIn: number };

export function Home() {
  const acc = useAsync(() => call<Accounts>("accounts_get"), []);
  const [device, setDevice] = useState<Device | null>(null);
  const [status, setStatus] = useState<string>("");
  const [error, setError] = useState<string>("");

  async function login() {
    setError(""); setStatus("");
    try {
      const d = await call<Device>("auth_start");
      setDevice(d);
      let wait = d.interval * 1000;
      const end = Date.now() + d.expiresIn * 1000;
      while (Date.now() < end) {
        await new Promise((r) => setTimeout(r, wait));
        const r = await call<{ state: string; name?: string }>("auth_poll", { deviceCode: d.deviceCode });
        if (r.state === "done") { setStatus(`Angemeldet als ${r.name}`); setDevice(null); acc.reload(); return; }
        if (r.state === "slow_down") wait += 5000;
      }
      setError("Der Anmeldecode ist abgelaufen."); setDevice(null);
    } catch (e) { setError(msg(e)); setDevice(null); }
  }

  return (
    <>
      <h2>Willkommen bei Males Client</h2>
      {error && <Notice kind="error">{error}</Notice>}
      {status && <Notice kind="ok">{status}</Notice>}
      <Card title="Konto">
        {acc.error && <Notice kind="error">{acc.error}</Notice>}
        {acc.data && acc.data.accounts.length === 0 && <p>Noch kein Konto angemeldet.</p>}
        {acc.data?.accounts.map((a) => (
          <div className="row" key={a.uuid}>
            <img className="skin" alt="" src={`https://mc-heads.net/avatar/${a.uuid}/32`} />
            <b>{a.name}</b>{acc.data!.active === a.uuid ? <span className="badge">aktiv</span> : <button onClick={async () => { await call("account_switch", { uuid: a.uuid }); acc.reload(); }}>Wechseln</button>}
            <button className="ghost" onClick={async () => { await call("account_sign_out", { uuid: a.uuid }); acc.reload(); }}>Abmelden</button>
          </div>
        ))}
        {device ? (
          <Notice kind="info">Öffne <b>{device.url}</b> und gib den Code <b className="code">{device.userCode}</b> ein. Dieses Fenster wartet auf die Bestätigung.</Notice>
        ) : <button onClick={login}>Mit Microsoft anmelden</button>}
      </Card>
    </>
  );
}
