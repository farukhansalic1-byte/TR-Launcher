import { useEffect, useState } from "react";
import { PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";
import { useStore } from "../lib/store";
import { settings } from "../lib/settings";

export default function Settings() {
  const s = useStore(settings);
  const set = (p: Partial<typeof s>) => settings.set((x) => ({ ...x, ...p }));
  const [sys, setSys] = useState<{ total_ram_mb: number; default_game_dir: string } | null>(null);
  const [java, setJava] = useState("");
  const [runtimes, setRuntimes] = useState<{ component: string; version: string; major: number | null }[]>([]);
  useEffect(() => { if (isDesktop) import("../lib/tauri").then((t) => { t.systemInfo().then(setSys); t.listRuntimes().then(setRuntimes); }); }, []);
  const maxRam = sys ? Math.max(1024, Math.floor((sys.total_ram_mb * 0.75) / 512) * 512) : 16384;
  async function checkJava() {
    const t = await import("../lib/tauri");
    const j = await t.javaInfo();
    setJava(j.found ? `Java ${j.major} çalışıyor.` : s.javaPath ? "Bu yolda çalışan Java bulunamadı." : "Sistemde Java yok; sorun değil, oyun başlarken Mojang'ın Java'sı otomatik indirilir.");
  }
  async function pick() { const t = await import("../lib/tauri"); const d = await t.pickFolder(); if (d) set({ gameDir: d }); }
  return (
    <div className="stack" style={{ gap: 18 }}>
      <PageHead title="Ayarlar" desc="Değişiklikler otomatik kaydedilir." />
      <div className="grid g2">
        <div className="card stack"><h2>Görünüm</h2>
          <div className="field"><label>Tema</label><div className="seg" role="tablist" style={{ justifySelf: "start" }}>
            {(["siyah", "antrasit"] as const).map((t) => <button key={t} role="tab" aria-selected={s.theme === t} onClick={() => set({ theme: t })}>{t === "siyah" ? "Siyah" : "Antrasit"}</button>)}</div></div>
          <p className="muted" style={{ fontSize: 13 }}>Dil: Türkçe. İngilizce çeviri henüz yok.</p></div>
        <div className="card stack"><h2>Bellek (RAM)</h2>
          <div className="field"><label htmlFor="ram">Ayrılan bellek: {(s.ramMb / 1024).toFixed(1)} GB</label>
            <input id="ram" type="range" min={1024} max={maxRam} step={512} value={s.ramMb} onChange={(e) => set({ ramMb: +e.target.value })} /></div>
          <p className="muted" style={{ fontSize: 13 }}>{sys ? `Sistemde ${(sys.total_ram_mb / 1024).toFixed(1)} GB RAM var; üst sınır %75 ile kısıtlı.` : "Toplam RAM yalnızca masaüstü uygulamasında algılanır."}</p></div>
        <div className="card stack"><h2>Java</h2>
          <div className="field"><label htmlFor="jp">Java yolu (isteğe bağlı)</label><input id="jp" className="input" value={s.javaPath} onChange={(e) => set({ javaPath: e.target.value })} placeholder="C:\Program Files\Java\...\javaw.exe" /></div>
          <div className="field"><label htmlFor="ja">JVM argümanları</label><input id="ja" className="input" value={s.jvmArgs} onChange={(e) => set({ jvmArgs: e.target.value })} /></div>
          <p className="muted" style={{ fontSize: 13 }}>Boş bırakırsan her Minecraft sürümü için doğru Java, Mojang'dan otomatik indirilir.</p>
          <div className="row"><button className="btn sm" disabled={!isDesktop} onClick={checkJava}>Java'yı denetle</button><span className="muted" style={{ fontSize: 13 }}>{java}</span></div>
          {isDesktop && <div className="row wrap">{runtimes.length ? runtimes.map((r) => <span key={r.component} className="chip ok">Java {r.major ?? "?"} · {r.version}</span>) : <span className="muted" style={{ fontSize: 13 }}>İndirilmiş Java yok.</span>}</div>}</div>
        <div className="card stack"><h2>Depolama</h2>
          <div className="field"><label htmlFor="gd">Oyun klasörü</label><input id="gd" className="input" value={s.gameDir} onChange={(e) => set({ gameDir: e.target.value })} placeholder="Boşsa varsayılan klasör" /></div>
          <div className="row"><button className="btn sm" disabled={!isDesktop} onClick={pick}>Klasör seç</button>{sys && !s.gameDir && <span className="muted" style={{ fontSize: 12 }}>{sys.default_game_dir}</span>}</div></div>
        <div className="card stack"><h2>CurseForge</h2>
          <div className="field"><label htmlFor="cf">API anahtarı</label><input id="cf" className="input" type="password" value={s.curseforgeKey} onChange={(e) => set({ curseforgeKey: e.target.value })} /></div>
          <p className="muted" style={{ fontSize: 13 }}>Anahtar şu an tarayıcı deposunda duruyor. Masaüstü sürümünde işletim sistemi kasasına taşınacak.</p></div>
        <div className="card stack"><h2>Hakkında</h2><p className="muted">TürkiyeCraft Launcher 0.1.0 (geliştirme). Resmî Minecraft dosyalarını dağıtmaz; Mojang sunucularından indirir.</p></div>
      </div>
    </div>
  );
}
