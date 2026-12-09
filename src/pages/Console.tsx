import { useEffect, useRef } from "react";
import { Empty, PageHead } from "../components/ui";
import { useStore } from "../lib/store";
import { logs } from "../lib/settings";

export default function Console() {
  const l = useStore(logs);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.scrollTo({ top: ref.current.scrollHeight }); }, [l.length]);
  const text = l.map((x) => `${new Date(x.t).toLocaleTimeString("tr-TR")} ${x.msg}`).join("\n");
  return (
    <div className="stack" style={{ gap: 14 }}>
      <PageHead title="Konsol ve hata kayıtları" desc="Launcher'ın kendi olayları. Oyun çıktısı, başlatma bağlanınca buraya gelecek." right={<div className="row">
        <button className="btn sm" disabled={!l.length} onClick={() => navigator.clipboard.writeText(text)}>Kopyala</button>
        <button className="btn sm" disabled={!l.length} onClick={() => logs.set([])}>Temizle</button></div>} />
      {l.length === 0 ? <Empty title="Kayıt yok" /> : (
        <div className="console selectable" ref={ref}>{l.map((x, i) => <div key={i} className={x.lvl}>{new Date(x.t).toLocaleTimeString("tr-TR")}  {x.msg}</div>)}</div>)}
    </div>
  );
}
