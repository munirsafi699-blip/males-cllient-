import { useEffect, useState, type ReactNode } from "react";
import { call, msg, type Profile } from "./api";

export function useAsync<T>(fn: () => Promise<T>, deps: unknown[]) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    fn().then((d) => alive && (setData(d), setError(null))).catch((e) => alive && setError(msg(e)));
    return () => { alive = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, tick]);
  return { data, error, reload: () => setTick((t) => t + 1) };
}

export function Card({ title, children }: { title?: string; children: ReactNode }) {
  return <section className="card">{title && <h3>{title}</h3>}{children}</section>;
}

export function Notice({ kind, children }: { kind: "error" | "ok" | "info"; children: ReactNode }) {
  return <div className={`notice ${kind}`}>{children}</div>;
}

export function ProfilePicker({ value, onChange }: { value: string; onChange: (id: string) => void }) {
  const { data, error } = useAsync(() => call<Profile[]>("profiles_list"), []);
  useEffect(() => { if (!value && data && data.length) onChange(data[0].id); }, [data]); // eslint-disable-line
  if (error) return <Notice kind="error">{error}</Notice>;
  if (data && data.length === 0) return <Notice kind="info">Es gibt noch kein Profil. Lege zuerst eines unter „Profiles“ an.</Notice>;
  return (
    <select value={value} onChange={(e) => onChange(e.target.value)}>
      {(data ?? []).map((p) => <option key={p.id} value={p.id}>{p.name} · {p.mcVersion} · {p.loader}</option>)}
    </select>
  );
}

export function NotYet({ phase, what }: { phase: string; what: string }) {
  return (
    <Card title="Noch nicht gebaut">
      <p>{what} gehört zu <b>{phase}</b> und ist noch nicht implementiert. Diese Seite zeigt deshalb bewusst keine Bedienelemente.</p>
    </Card>
  );
}
