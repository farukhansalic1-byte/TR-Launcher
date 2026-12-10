import { useEffect, useState } from "react";
import type { Go } from "../app/App";
import { DesktopNote, Empty, Icon } from "../components/ui";
import { isDesktop, isAndroid, ANDROID_LAUNCH_REASON } from "../lib/backend";
import { useStore } from "../lib/store";
import { downloads, log, profiles, settings } from "../lib/settings";
import { NAV } from "../app/nav";

interface News { title: string; version: string; kind: string; date?: string | null }

export default function Home({ go }: { go: Go }) {
  const [edition, setEdition] = useState<"java" | "bedrock">("java");
  const pr = useStore(profiles);
  const dl = useStore(downloads);
  const sel = pr.list.find((p) => p.id === pr.selected);
  const st = useStore(settings);
  const signedIn = !!st.account;
  const [news, setNews] = useState<News[] | null>(null);
  const [newsErr, setNewsErr] = useState("");

  useEffect(() => {
    if (!isDesktop) { setNewsErr("Haberler yalnızca masaüstü uygulamasında yüklenir."); return; }
    let alive = true;
    import("../lib/tauri").then((t) => t.getNews()).then((n) => { if (alive) setNews(n); })
      .catch((e) => { if (!alive) return; setNewsErr("Haberler alınamadı. İnternet bağlantını kontrol edip sayfayı yeniden aç."); log("e", `Haber isteği başarısız: ${e}`); });
    return () => { alive = false; };
  }, []);

  const [launching, setLaunching] = useState(false);
  const [playErr, setPlayErr] = useState("");
  async function play() {
    if (!sel) return;
    setLaunching(true); setPlayErr("");
    try {
      const t = await import("../lib/tauri");
      await t.launchGame(sel.versionId ?? sel.mcVersion, sel.ramMb, sel.id);
      profiles.set((x) => ({ ...x, list: x.list.map((p) => (p.id === sel.id ? { ...p, lastPlayed: Date.now() } : p)) }));
      log("i", `${sel.name} başlatıldı.`);
    } catch (e) { setPlayErr(String(e)); log("e", `Başlatma hatası: ${e}`); }
    finally { setTimeout(() => setLaunching(false), 3000); }
  }
  const canPlay = isDesktop && !isAndroid && edition === "java" && !!sel && signedIn && !launching && (sel?.loader === "Vanilla" || !!sel?.versionId);
  const why = isAndroid ? ANDROID_LAUNCH_REASON
    : edition === "bedrock" ? "Bedrock başlatma henüz bağlanmadı."
    : !isDesktop ? "Oyunu başlatmak için uygulama gerekir."
    : !sel ? "Önce Java sayfasında bir profil oluştur."
    : sel.loader !== "Vanilla" && !sel.versionId ? `${sel.loader} henüz kurulmadı. Java sayfasında profilin "Kur" butonunu kullan.`
    : !signedIn ? "Oyunu başlatmak için önce Hesap sayfasından lisanslı Microsoft hesabınla giriş yap. Demo modu otomatik açılmaz."
    : "";

  return (
    <div className="stack" style={{ gap: 20 }}>
      <div className="seg" role="tablist" style={{ justifySelf: "start" }}>
        {(["java", "bedrock"] as const).map((e) => (
          <button key={e} role="tab" aria-selected={edition === e} onClick={() => setEdition(e)}>{e === "java" ? "Java Edition" : "Bedrock Edition"}</button>
        ))}
      </div>

      <section className="hero">
        <h1>{edition === "java" ? "Java Edition" : "Bedrock Edition"}</h1>
        <p className="muted">
          {edition === "java"
            ? sel ? `Seçili profil: ${sel.name} · ${sel.mcVersion} · ${sel.loader}` : "Henüz profil yok."
            : "Bedrock için Microsoft Store veya Xbox uygulamasındaki resmî kurulum kullanılır."}
        </p>
        <p className="muted" style={{ fontSize: 13 }}>
          {sel?.lastPlayed ? `Son oynanan: ${new Date(sel.lastPlayed).toLocaleString("tr-TR")}` : "Son oynanan sürüm: henüz oynanmadı"}
        </p>
        <div className="row" style={{ marginTop: 16 }}>
          <button className="btn primary play" disabled={!canPlay} onClick={play}>{launching ? "BAŞLATILIYOR" : "OYNA"}</button>
          {!sel && edition === "java" && <button className="btn" onClick={() => go("java")}>Profil oluştur</button>}
        </div>
        {why && <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{why}</p>}
        {playErr && <div className="note err" style={{ marginTop: 10 }}>{playErr}</div>}
        {isDesktop && sel && signedIn && !launching && !playErr && !isAndroid && <p className="muted" style={{ fontSize: 12, marginTop: 8 }}>Hesap: {st.accountName || "Microsoft hesabı"} · Minecraft: Java Edition (tam oyun)</p>}
      </section>

      {!isDesktop && <DesktopNote />}

      <div className="grid g3">
        {NAV.filter((n) => ["mods", "versions", "bedrock"].includes(n.id)).map((n) => (
          <button key={n.id} className="card link" onClick={() => go(n.id)}>
            <span className="ico"><Icon d={n.icon} /></span>
            <span><h3>{n.title}</h3><span className="muted" style={{ fontSize: 13 }}>
              {n.id === "mods" ? "Modrinth'te mod ara" : n.id === "versions" ? "Minecraft sürümlerini gör" : "Paketleri ve dünyaları yönet"}
            </span></span>
          </button>
        ))}
      </div>

      <div className="grid g2">
        <div className="card stack">
          <h2>Oyuncu</h2>
          {signedIn ? <p><strong>{st.accountName}</strong><br /><span className="muted" style={{ fontSize: 13 }}>Java Edition lisanslı hesap</span></p> : <Empty title="Hesap eklenmedi"><button className="btn sm" onClick={() => go("account")}>Hesap ekle</button></Empty>}
        </div>
        <div className="card stack">
          <h2>İndirme durumu</h2>
          {dl.length ? dl.slice(-3).map((d) => <div key={d.id}>{d.label} · {d.state}</div>) : <p className="muted">Devam eden indirme yok.</p>}
        </div>
      </div>

      <div className="card stack">
        <h2>Haberler ve duyurular</h2>
        {newsErr ? <div className="note err">{newsErr}</div>
          : !news ? <div className="skeleton" />
          : <div className="grid g2">{news.map((n) => (
              <div key={n.version} className="card" style={{ background: "var(--bg-2)" }}>
                <span className="chip">{n.kind === "release" ? "Sürüm" : "Snapshot"} {n.version}</span>
                <h3 style={{ marginTop: 8 }}>{n.title}</h3>
              </div>))}</div>}
      </div>
    </div>
  );
}
