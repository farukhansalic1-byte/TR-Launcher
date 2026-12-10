import { useCallback, useEffect, useState } from "react";
import { DesktopNote, Empty, PageHead, fmtNum } from "../components/ui";
import { DESKTOP_ONLY_REASON, isDesktop } from "../lib/backend";
import { useStore } from "../lib/store";
import { LOADERS, log, profiles, settings } from "../lib/settings";
import type { LockEntry, UpdateInfo } from "../lib/tauri";
import { searchModrinth, type ModHit } from "../lib/modrinth";

const TYPES = [["mod", "Modlar"], ["resourcepack", "Kaynak paketleri"], ["shader", "Shader'lar"], ["modpack", "Mod paketleri"]] as const;
const CATS = [["", "Tümü"], ["optimization", "Performans"], ["utility", "Araçlar"], ["adventure", "Macera"], ["technology", "Teknoloji"], ["decoration", "Dekorasyon"]] as const;
const SORTS = [["relevance", "İlgi"], ["downloads", "İndirme"], ["follows", "Takip"], ["updated", "Güncelleme"]] as const;

export default function Mods() {
  const s = useStore(settings);
  const [source, setSource] = useState<"modrinth" | "curseforge">("modrinth");
  const [type, setType] = useState("mod");
  const [q, setQ] = useState("");
  const [loader, setLoader] = useState("");
  const [mc, setMc] = useState("");
  const [cat, setCat] = useState("");
  const [sort, setSort] = useState("downloads");
  const [hits, setHits] = useState<ModHit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [err, setErr] = useState("");
  const pr = useStore(profiles);
  const modProfiles = pr.list.filter((p) => p.loader !== "Vanilla");
  const [target, setTarget] = useState<string>("");
  const prof = modProfiles.find((p) => p.id === target) ?? modProfiles.find((p) => p.id === pr.selected) ?? modProfiles[0];
  const [locks, setLocks] = useState<LockEntry[]>([]);
  const [updates, setUpdates] = useState<UpdateInfo[]>([]);
  const [busy, setBusy] = useState("");
  const [info, setInfo] = useState("");

  const reload = useCallback(async () => { if (isDesktop && prof) { const t = await import("../lib/tauri"); setLocks(await t.modList(prof.id)); } else setLocks([]); }, [prof]);
  useEffect(() => { reload().catch(() => setLocks([])); setUpdates([]); }, [reload]);
  useEffect(() => { if (prof) { setMc(prof.mcVersion); setLoader(prof.loader); } }, [prof?.id]);

  async function installMod(projectId: string) {
    if (!prof) return;
    setBusy(projectId); setErr(""); setInfo("");
    try {
      const t = await import("../lib/tauri");
      const done = await t.modInstall(prof.id, projectId, prof.mcVersion, prof.loader);
      setInfo(done.length ? `Kuruldu: ${done.map((d) => `${d.title} ${d.version_number}`).join(", ")}` : "Zaten güncel ve kurulu.");
      await reload();
    } catch (e) { setErr(String(e)); log("e", `Mod kurulumu: ${e}`); } finally { setBusy(""); }
  }
  async function removeMod(projectId: string) {
    if (!prof) return;
    try { const t = await import("../lib/tauri"); await t.modRemove(prof.id, projectId); await reload(); } catch (e) { setErr(String(e)); }
  }
  async function checkUpdates() {
    if (!prof) return;
    setBusy("upd"); setErr("");
    try { const t = await import("../lib/tauri"); const u = await t.modCheckUpdates(prof.id, prof.mcVersion, prof.loader); setUpdates(u); setInfo(u.length ? "" : "Tüm modlar güncel."); } catch (e) { setErr(String(e)); } finally { setBusy(""); }
  }

  useEffect(() => {
    if (source !== "modrinth") return;
    const ac = new AbortController();
    setHits(null); setErr("");
    const t = setTimeout(() => {
      searchModrinth({ query: q, type, loader, mcVersion: mc.trim(), category: cat, sort, offset: 0 }, ac.signal)
        .then((r) => { setHits(r.hits); setTotal(r.total_hits); })
        .catch((e) => { if (ac.signal.aborted) return; setErr(typeof e === "string" ? e : "Arama başarısız oldu. Bağlantını kontrol edip tekrar dene."); log("e", `Modrinth arama: ${e}`); });
    }, 300);
    return () => { clearTimeout(t); ac.abort(); };
  }, [source, type, q, loader, mc, cat, sort]);

  return (
    <div className="stack" style={{ gap: 18 }}>
      <PageHead title="Mod Merkezi" desc="Modrinth üzerinden gerçek arama. Uyumluluk için sürüm ve yükleyici filtrele." />
      {!isDesktop && <DesktopNote />}
      <div className="grid g2">
        <button className={`card link`} style={source === "modrinth" ? { borderColor: "var(--red)" } : {}} onClick={() => setSource("modrinth")}><div><h3>Modrinth</h3><span className="muted" style={{ fontSize: 13 }}>Açık topluluk platformu</span></div></button>
        <button className={`card link`} style={source === "curseforge" ? { borderColor: "var(--red)" } : {}} onClick={() => setSource("curseforge")}><div><h3>CurseForge</h3><span className="muted" style={{ fontSize: 13 }}>{s.curseforgeKey ? "API anahtarı kayıtlı" : "API anahtarı gerekli"}</span></div></button>
      </div>

      {isDesktop && (
        <div className="card stack">
          <div className="row wrap"><h3 style={{ flex: 1 }}>Hedef profil</h3>
            {modProfiles.length > 0 ? <select className="input" style={{ width: 280 }} aria-label="Hedef profil" value={prof?.id} onChange={(e) => setTarget(e.target.value)}>
              {modProfiles.map((p) => <option key={p.id} value={p.id}>{p.name} · {p.mcVersion} {p.loader}</option>)}</select> : null}
            <button className="btn sm" disabled={!prof || !locks.length || busy === "upd"} onClick={checkUpdates}>Güncellemeleri denetle</button></div>
          {modProfiles.length === 0 && <div className="note">Mod kurmak için Java sayfasında Fabric, Quilt, Forge veya NeoForge profili oluştur.</div>}
          {info && <div className="chip ok" style={{ justifySelf: "start" }}>{info}</div>}
          {locks.length > 0 && <div className="stack">{locks.map((m) => {
            const up = updates.find((u) => u.project_id === m.project_id);
            return <div key={m.project_id} className="row"><span style={{ flex: 1 }}>{m.title} <span className="muted">{m.version_number}{m.dependency ? " · bağımlılık" : ""}</span></span>
              {up && <button className="btn sm primary" disabled={!!busy} onClick={async () => { await installMod(m.project_id); setUpdates((x) => x.filter((y) => y.project_id !== m.project_id)); }}>{up.latest} sürümüne güncelle</button>}
              <button className="btn sm danger" onClick={() => removeMod(m.project_id)}>Kaldır</button></div>; })}</div>}
        </div>
      )}
      {source === "curseforge" ? (
        <Empty title="CurseForge entegrasyonu henüz bağlanmadı">
          CurseForge API'si anahtar ister. Anahtarını Ayarlar sayfasına girebilirsin; istekler masaüstü arka ucundan yapılacak (anahtarı tarayıcıya açmamak için).
        </Empty>
      ) : (<>
        <div className="row wrap">
          <div className="seg" role="tablist">{TYPES.map(([k, l]) => <button key={k} role="tab" aria-selected={type === k} onClick={() => setType(k)}>{l}</button>)}</div>
        </div>
        <div className="grid filters" style={{ gridTemplateColumns: "2fr 1fr 1fr 1fr", gap: 10 }}>
          <input className="input" placeholder="Ara…" aria-label="Ara" value={q} onChange={(e) => setQ(e.target.value)} />
          <input className="input" placeholder="MC sürümü (1.21.1)" aria-label="Minecraft sürümü" value={mc} onChange={(e) => setMc(e.target.value)} />
          <select className="input" aria-label="Yükleyici" value={loader} onChange={(e) => setLoader(e.target.value)} disabled={type !== "mod"}>
            <option value="">Tüm yükleyiciler</option>{LOADERS.filter((l) => l !== "Vanilla").map((l) => <option key={l}>{l}</option>)}
          </select>
          <select className="input" aria-label="Sırala" value={sort} onChange={(e) => setSort(e.target.value)}>{SORTS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
        </div>
        <div className="row wrap">{CATS.map(([k, l]) => <button key={k} className={`chip ${cat === k ? "on" : ""}`} onClick={() => setCat(k)}>{l}</button>)}</div>

        {err ? <div className="note err">{err}</div> : !hits ? <div className="stack">{[0, 1, 2].map((i) => <div key={i} className="skeleton" />)}</div>
          : hits.length === 0 ? <Empty title="Sonuç yok">Filtreleri gevşetmeyi dene.</Empty>
          : (<>
            <p className="muted" style={{ fontSize: 13 }}>{total.toLocaleString("tr-TR")} sonuç</p>
            <div className="stack">{hits.map((h) => (
              <div key={h.project_id} className="card mod">
                {h.icon_url ? <img src={h.icon_url} alt="" loading="lazy" /> : <div className="ph" />}
                <div><h3>{h.title}</h3><p>{h.description}</p>
                  <div className="row wrap" style={{ marginTop: 6 }}>
                    <span className="chip">{fmtNum(h.downloads)} indirme</span>
                    {mc && h.versions.includes(mc.trim()) && <span className="chip ok">{mc.trim()} uyumlu</span>}
                    {h.categories.filter((c) => ["fabric", "forge", "neoforge", "quilt"].includes(c)).map((c) => <span key={c} className="chip">{c}</span>)}
                  </div></div>
                <button className="btn sm primary" disabled={!isDesktop || !prof || busy === h.project_id || type !== "mod"} title={!isDesktop ? DESKTOP_ONLY_REASON : type !== "mod" ? "Şimdilik yalnızca modlar kurulabilir." : !prof ? "Önce modlu bir profil oluştur." : ""} onClick={() => installMod(h.project_id)}>{locks.some((l) => l.project_id === h.project_id) ? "Kurulu" : busy === h.project_id ? "Kuruluyor…" : "Yükle"}</button>
              </div>))}</div>
          </>)}
      </>)}
    </div>
  );
}
