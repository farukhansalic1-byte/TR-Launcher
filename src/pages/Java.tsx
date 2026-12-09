import { useCallback, useEffect, useState } from "react";
import { DesktopNote, Empty, PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";
import { useStore } from "../lib/store";
import { LOADERS, log, profiles, settings, type Loader } from "../lib/settings";
import { loadManifest, type McVersion } from "../lib/mojang";
import { downloads } from "../lib/settings";
import type { Profile } from "../lib/settings";

export default function Java() {
  const pr = useStore(profiles);
  const s = useStore(settings);
  const [versions, setVersions] = useState<McVersion[]>([]);
  const [err, setErr] = useState("");
  const [name, setName] = useState("");
  const [mc, setMc] = useState("");
  const [loader, setLoader] = useState<Loader>("Vanilla");
  const [installed, setInstalled] = useState<string[]>([]);
  const [msg, setMsg] = useState("");
  const dl = useStore(downloads);
  const refresh = useCallback(() => { if (isDesktop) import("../lib/tauri").then((t) => t.listInstalled().then(setInstalled)); }, []);
  useEffect(() => { refresh(); }, [refresh]);
  useEffect(() => { if (dl.some((d) => d.state === "done")) refresh(); }, [dl, refresh]);

  async function setup(p: Profile) {
    setMsg("");
    try {
      const t = await import("../lib/tauri");
      let vid = p.mcVersion;
      if (p.loader === "Vanilla") await t.installVersion(p.mcVersion);
      else vid = await t.installLoader(p.loader as "Fabric" | "Quilt" | "Forge" | "NeoForge", p.mcVersion);
      profiles.set((x) => ({ ...x, list: x.list.map((q) => (q.id === p.id ? { ...q, versionId: vid } : q)) }));
      log("i", `${p.name}: ${vid} hazır.`);
      refresh();
    } catch (e) { setMsg(`${p.name} kurulamadı: ${e}`); }
  }

  useEffect(() => {
    loadManifest().then((m) => { setVersions(m.versions.filter((v) => v.type === "release")); setMc((c) => c || m.latest.release); })
      .catch((e) => { setErr("Sürüm listesi alınamadı. Bağlantını kontrol et."); log("e", `Sürüm listesi: ${e}`); });
  }, []);

  function create() {
    if (!name.trim() || !mc) return;
    const p = { id: crypto.randomUUID(), name: name.trim(), mcVersion: mc, loader, ramMb: s.ramMb };
    profiles.set((x) => ({ list: [...x.list, p], selected: x.selected ?? p.id }));
    log("i", `Profil oluşturuldu: ${p.name} (${mc}, ${loader})`);
    setName("");
  }

  return (
    <div className="stack" style={{ gap: 20 }}>
      <PageHead title="Java Edition" desc="Profil oluştur, yükleyici ve sürüm seç." />
      {!isDesktop && <DesktopNote />}
      <div className="card stack">
        <h2>Yeni profil</h2>
        <div className="grid g3">
          <div className="field"><label htmlFor="pn">Ad</label><input id="pn" className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="Örn. Survival" /></div>
          <div className="field"><label htmlFor="pv">Minecraft sürümü</label>
            <select id="pv" className="input" value={mc} onChange={(e) => setMc(e.target.value)} disabled={!versions.length}>
              {versions.slice(0, 80).map((v) => <option key={v.id}>{v.id}</option>)}
            </select></div>
          <div className="field"><label>Yükleyici</label>
            <div className="row wrap">{LOADERS.map((l) => <button key={l} className={`chip ${loader === l ? "on" : ""}`} onClick={() => setLoader(l)}>{l}</button>)}</div></div>
        </div>
        {err && <div className="note err">{err}</div>}
        <div className="row"><button className="btn primary" onClick={create} disabled={!name.trim() || !mc}>Profil oluştur</button></div>
      </div>

      <div className="stack">
        <h2>Profiller</h2>
        {msg && <div className="note err">{msg}</div>}
        {pr.list.length === 0 ? <Empty title="Henüz profil yok">Yukarıdan ilk profilini oluştur.</Empty> :
          pr.list.map((p) => (
            <div key={p.id} className="card row">
              <div style={{ flex: 1 }}><h3>{p.name}</h3>
                <div className="row" style={{ marginTop: 6 }}><span className="chip">{p.mcVersion}</span><span className="chip">{p.loader}</span><span className="chip">{p.ramMb} MB</span></div></div>
              {installed.includes(p.versionId ?? p.mcVersion) && (p.loader === "Vanilla" || p.versionId) ? <span className="chip ok">Kurulu</span>
                : <button className="btn sm primary" disabled={!isDesktop || dl.some((d) => d.state === "active")} onClick={() => setup(p)}>Kur</button>}
              <button className="btn sm" disabled={pr.selected === p.id} onClick={() => profiles.set((x) => ({ ...x, selected: p.id }))}>{pr.selected === p.id ? "Seçili" : "Seç"}</button>
              <button className="btn sm danger" onClick={() => profiles.set((x) => ({ list: x.list.filter((q) => q.id !== p.id), selected: x.selected === p.id ? null : x.selected }))}>Sil</button>
            </div>))}
      </div>
    </div>
  );
}
