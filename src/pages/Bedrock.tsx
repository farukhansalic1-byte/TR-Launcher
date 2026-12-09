import { DesktopNote, Empty, PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";

const PATH = "%LOCALAPPDATA%\\Packages\\Microsoft.MinecraftUWP_8wekyb3d8bbwe\\LocalState\\games\\com.mojang";

export default function Bedrock() {
  return (
    <div className="stack" style={{ gap: 20 }}>
      <PageHead title="Bedrock Edition" desc="Resmî Microsoft Store/Xbox kurulumunu algılar ve paketlerini yönetir." />
      {!isDesktop && <DesktopNote />}
      <div className="card stack">
        <h2>Kurulum durumu</h2>
        <Empty title="Algılama henüz bağlanmadı">Kurulu Bedrock, masaüstü arka ucu yazılınca burada görünecek.</Empty>
        <div className="row"><button className="btn" disabled>Yeniden algıla</button><button className="btn primary" disabled>Bedrock'u başlat</button></div>
      </div>
      <div className="grid g3">
        {["Resource Pack", "Behavior Pack", "Dünyalar"].map((t) => (
          <div key={t} className="card stack"><h3>{t}</h3><p className="muted" style={{ fontSize: 13 }}>Kurulu {t === "Dünyalar" ? "dünya" : "paket"} listesi masaüstü sürümünde okunacak.</p><button className="btn sm" disabled>İçe aktar</button></div>
        ))}
      </div>
      <div className="card stack">
        <h3>Veri klasörü</h3>
        <code className="selectable muted">{PATH}</code>
      </div>
    </div>
  );
}
