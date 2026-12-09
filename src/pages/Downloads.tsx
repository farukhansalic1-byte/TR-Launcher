import { Empty, PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";
import { useStore } from "../lib/store";
import { downloads } from "../lib/settings";

const STATE: Record<string, string> = { active: "İndiriliyor", done: "Tamamlandı", error: "Hata", cancelled: "İptal edildi" };
const mb = (n: number) => (n / 1048576).toFixed(1);

export default function Downloads() {
  const d = useStore(downloads);
  const finished = d.filter((i) => i.state !== "active");
  return (
    <div className="stack" style={{ gap: 18 }}>
      <PageHead title="İndirme yöneticisi" desc="Java, sürüm, yükleyici ve mod indirmeleri burada görünür." right={<button className="btn sm" disabled={!finished.length} onClick={() => downloads.set((x) => x.filter((i) => i.state === "active"))}>Bitenleri temizle</button>} />
      {d.length === 0 ? <Empty title="İndirme yok">Bir sürüm, Java veya mod indirdiğinde yüzde, hız ve durum burada görünür.</Empty> :
        d.map((i) => {
          const pct = Math.round((i.done / Math.max(1, i.total)) * 100);
          return (
            <div key={i.id} className="card stack">
              <div className="row"><h3 style={{ flex: 1 }}>{i.label}</h3>
                <span className={`chip ${i.state === "done" ? "ok" : i.state === "error" ? "red" : i.state === "cancelled" ? "warn" : ""}`}>{STATE[i.state]}</span>
                {i.state === "active" && isDesktop && <button className="btn sm danger" onClick={async () => (await import("../lib/tauri")).cancelTask(i.id)}>İptal</button>}</div>
              <div className="bar"><i style={{ width: `${i.state === "done" ? 100 : pct}%` }} /></div>
              <span className="muted" style={{ fontSize: 13 }}>
                {i.total ? `%${i.state === "done" ? 100 : pct} · ${mb(i.done)} / ${mb(i.total)} MB` : i.state === "active" ? "Hazırlanıyor…" : i.state === "cancelled" ? "İptal edildi. Tekrar denersen indirilen geçerli dosyalar yeniden indirilmez." : ""}{i.state === "active" ? ` · ${(i.speed / 1048576).toFixed(1)} MB/sn` : ""}
              </span>
              {i.error && i.state === "error" && <div className="note err">{i.error}</div>}
            </div>);
        })}
    </div>
  );
}
