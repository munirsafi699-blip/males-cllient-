import { useEffect, useState, type ReactNode } from "react";
import { Home } from "./pages/Home";
import { Play } from "./pages/Play";
import { Profiles } from "./pages/Profiles";
import { Mods } from "./pages/Mods";
import { Texturepacks } from "./pages/Texturepacks";
import { Studio } from "./pages/Studio";
import { Performance } from "./pages/Performance";
import { Settings } from "./pages/Settings";
import { NotYet } from "./ui";

const PAGES: [string, string, () => ReactNode][] = [
  ["Home", "⌂", Home], ["Play", "▶", Play], ["Profiles", "☰", Profiles], ["Mods", "⚙", Mods], ["Texturepacks", "▦", Texturepacks],
  ["Males Texture Studio", "✎", Studio],
  ["Cosmetics", "✦", () => <NotYet phase="Phase 6" what="Das Cosmetics-System (Capes, Flügel, Hüte, Synchronisation)" />],
  ["Friends", "☺", () => <NotYet phase="Phase 6" what="Das Freundesystem (benötigt ein eigenes Backend)" />],
  ["Performance", "⚡", Performance], ["Settings", "☼", Settings],
];

export function App() {
  const [i, setI] = useState(0);
  useEffect(() => { try { const c = localStorage.getItem("males.accent"); if (c) document.documentElement.style.setProperty("--accent", c); } catch { /* egal */ } }, []);
  const Page = PAGES[i][2];
  return (
    <div className="shell">
      <nav><div className="logo">MALES</div>{PAGES.map(([name, icon], k) => <button key={name} className={k === i ? "nav on" : "nav"} onClick={() => setI(k)}><span>{icon}</span>{name}</button>)}</nav>
      <main key={i} className="page"><Page /></main>
    </div>
  );
}
