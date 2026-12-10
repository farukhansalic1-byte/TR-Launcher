import { useEffect, useState } from "react";
import { NAV, type PageId } from "./nav";
import { Icon, Logo } from "../components/ui";
import { useStore } from "../lib/store";
import { downloads, profiles, settings } from "../lib/settings";
import { isDesktop } from "../lib/backend";
import Home from "../pages/Home";
import Java from "../pages/Java";
import Bedrock from "../pages/Bedrock";
import Mods from "../pages/Mods";
import Versions from "../pages/Versions";
import Downloads from "../pages/Downloads";
import Account from "../pages/Account";
import Console from "../pages/Console";
import Settings from "../pages/Settings";

export type Go = (p: PageId) => void;
/** Telefonda alt menüde değil, "Daha" panelinde görünen sayfalar. */
const SECONDARY: PageId[] = ["bedrock", "versions", "console", "settings"];

export default function App() {
  const [page, setPageRaw] = useState<PageId>("home");
  const [more, setMore] = useState(false);
  const setPage = (p: PageId) => { setPageRaw(p); setMore(false); };
  const s = useStore(settings);
  const dl = useStore(downloads);
  const pr = useStore(profiles);
  useEffect(() => { document.documentElement.dataset.theme = s.theme; }, [s.theme]);
  useEffect(() => { if (isDesktop) import("../lib/tauri").then((t) => t.wireEvents()); }, []);

  const active = dl.filter((d) => d.state === "active");
  const meta = NAV.find((n) => n.id === page)!;
  const selected = pr.list.find((p) => p.id === pr.selected);

  const view = {
    home: <Home go={setPage} />, java: <Java />, bedrock: <Bedrock />, mods: <Mods />, versions: <Versions />,
    downloads: <Downloads />, account: <Account />, console: <Console />, settings: <Settings />,
  }[page];

  return (
    <div className="app">
      <nav className="rail" aria-label="Ana menü">
        <div className="brand"><Logo /></div>
        {NAV.filter((n) => n.id !== "settings").map((n) => (
          <button key={n.id} className={`rail-btn${SECONDARY.includes(n.id) ? " sec" : ""}`} aria-current={page === n.id ? "page" : undefined} onClick={() => setPage(n.id)}>
            <Icon d={n.icon} /><span>{n.label}</span>
          </button>
        ))}
        <div className="rail-spacer" />
        <button className="rail-btn sec" aria-current={page === "settings" ? "page" : undefined} onClick={() => setPage("settings")}>
          <Icon d={NAV[NAV.length - 1].icon} /><span>Ayarlar</span>
        </button>
        <button className="rail-btn more" aria-expanded={more} aria-label="Daha fazla menü" onClick={() => setMore((m) => !m)}>
          <Icon d="M4 6h16M4 12h16M4 18h16" /><span>Daha</span>
        </button>
      </nav>
      {more && (
        <div className="sheet" role="menu" aria-label="Diğer sayfalar">
          {NAV.filter((n) => SECONDARY.includes(n.id)).map((n) => (
            <button key={n.id} role="menuitem" className="rail-btn" aria-current={page === n.id ? "page" : undefined} onClick={() => setPage(n.id)}><Icon d={n.icon} /><span>{n.title}</span></button>
          ))}
        </div>
      )}
      <header className="top">
        <div><div className="title">TÜRKİYECRAFT LAUNCHER</div><div className="sub">{meta.title}</div></div>
        <div className="grow" />
        <span className="chip hide-m">{selected ? `${selected.name} · ${selected.mcVersion} ${selected.loader}` : "Profil seçilmedi"}</span>
        <button className="chip" onClick={() => setPage("account")}>{s.accountName || "Hesap yok"}</button>
      </header>
      <main className="main"><div className="page" key={page}>{view}</div></main>
      <footer className="status">
        {active.length ? (<><span>{active[0].label}</span><div className="bar" style={{ width: 220 }}><i style={{ width: `${(active[0].done / Math.max(1, active[0].total)) * 100}%` }} /></div></>) : <span>İndirme yok</span>}
        <span style={{ flex: 1 }} />
        <span>v0.1.0 · geliştirme</span>
      </footer>
    </div>
  );
}
