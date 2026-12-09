import { useCallback, useEffect, useMemo, useState } from "react";
import { DesktopNote, Empty, PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";
import { useStore } from "../lib/store";
import { downloads, log } from "../lib/settings";
import { loadManifest, type Manifest } from "../lib/mojang";

const KINDS = [["release", "Sürüm"], ["snapshot", "Snapshot"], ["old_beta", "Beta"], ["old_alpha", "Alpha"]] as const;

export default function Versions() {
  const [m, setM] = useState<Manifest | null>(null);
  const [err, setErr] = useState("");
  const [kind, setKind] = useState<string>("release");
  const [q, setQ] = useState("");
  const [installed, setInstalled] = useState<string[]>([]);
  const dl = useStore(downloads);

  const refresh = useCallback(() => { if (isDesktop) import("../lib/tauri").then((t) => t.listInstalled().then(setInstalled)); }, []);
  useEffect(() => { loadManifest().then(setM).catch((e) => { setErr("Sürüm listesi alınamadı. Bağlantını kontrol edip sayfayı yeniden aç."); log("e", `Sürüm listesi: ${e}`); }); refresh(); }, [refresh]);
  useEffect(() => { if (dl.some((d) => d.state === "done")) refresh(); }, [dl, refresh]);
  const list = useMemo(() => (m?.versions ?? []).filter((v) => v.type === kind && v.id.includes(q.trim())).slice(0, 100), [m, kind, q]);

  async function install(id: string) {
    const t = await import("../lib/tauri");
    t.installVersion(id).catch((e) => setErr(`${id} kurulamadı: ${e}`));
  }
  async function remove(id: string) {
    const t = await import("../lib/tauri");
    try { await t.uninstallVersion(id); log("i", `${id} kaldırıldı.`); refresh(); } catch (e) { setErr(`${id} kaldırılamadı: ${e}`); }
  }

  return (
    <div className="stack" style={{ gap: 18 }}>
      <PageHead title="Sürümler" desc="Mojang'ın resmî sürüm listesi. Dosyalar Mojang sunucularından indirilir ve doğrulanır." />
      {!isDesktop && <DesktopNote />}
      <div className="row wrap">
        <div className="seg" role="tablist">{KINDS.map(([k, l]) => <button key={k} role="tab" aria-selected={kind === k} onClick={() => setKind(k)}>{l}</button>)}</div>
        <input className="input" style={{ width: 220 }} placeholder="Sürüm ara (1.21)" aria-label="Sürüm ara" value={q} onChange={(e) => setQ(e.target.value)} />
        {m && <span className="muted">Son sürüm: {m.latest.release}</span>}
      </div>
      {err && <div className="note err">{err}</div>}
      {!m && !err ? <div className="stack"><div className="skeleton" /><div className="skeleton" /></div>
        : m && list.length === 0 ? <Empty title="Eşleşen sürüm yok" />
        : <div className="grid g2">{list.map((v) => {
            const busy = dl.find((d) => d.id === v.id && d.state === "active");
            const has = installed.includes(v.id);
            return (
              <div key={v.id} className="card row"><div style={{ flex: 1 }}><h3>{v.id}</h3>
                <span className="muted" style={{ fontSize: 13 }}>{new Date(v.releaseTime).toLocaleDateString("tr-TR")}</span>
                {busy && <div className="bar" style={{ marginTop: 8 }}><i style={{ width: `${(busy.done / Math.max(1, busy.total)) * 100}%` }} /></div>}</div>
                {has && <span className="chip ok">Kurulu</span>}
                {has ? <button className="btn sm danger" onClick={() => remove(v.id)}>Kaldır</button>
                  : <button className="btn sm" disabled={!isDesktop || !!busy} onClick={() => install(v.id)}>{busy ? "İndiriliyor" : "İndir"}</button>}
              </div>);
          })}</div>}
    </div>
  );
}
