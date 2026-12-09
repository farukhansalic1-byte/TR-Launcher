import { DesktopNote, Empty, PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";

export default function Account() {
  return (
    <div className="stack" style={{ gap: 18 }}>
      <PageHead title="Hesap ve skin" desc="Oyunu başlatmak için lisanslı Microsoft hesabı gerekir." />
      {!isDesktop && <DesktopNote />}
      <div className="card stack">
        <Empty title="Hesap eklenmedi">Microsoft girişi masaüstü arka ucunda (Xbox Live → XSTS → Minecraft hizmetleri) yapılacak. Bunun için Azure'da kayıtlı bir uygulama kimliği ve Mojang onayı gerekir.</Empty>
        <div className="row"><button className="btn primary" disabled>Microsoft ile giriş yap</button></div>
      </div>
      <div className="card stack"><h3>Skin</h3><p className="muted">Hesap eklenince skin burada 3D önizlemeyle gösterilecek.</p></div>
    </div>
  );
}
