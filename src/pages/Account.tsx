import { useCallback, useEffect, useState } from "react";
import { DesktopNote, Empty, PageHead } from "../components/ui";
import { isDesktop } from "../lib/backend";
import { useStore } from "../lib/store";
import { log, settings } from "../lib/settings";
import type { AccountMeta } from "../lib/tauri";

function Head({ url }: { url: string | null }) {
  // Skin dokusundan yüz (8x8) + şapka katmanı; piksel netliğinde büyütülür.
  if (!url) return <div className="head ph" aria-hidden="true" />;
  return <div className="head" aria-hidden="true" style={{ backgroundImage: `url(${url}), url(${url})` }} />;
}

export default function Account() {
  const s = useStore(settings);
  const [accounts, setAccounts] = useState<AccountMeta[]>([]);
  const [ready, setReady] = useState(false);
  const [code, setCode] = useState<{ user_code: string; verification_uri: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");

  const reload = useCallback(async () => {
    if (!isDesktop) return;
    const t = await import("../lib/tauri");
    const list = await t.listAccounts();
    setAccounts(list);
    const cur = list.find((a) => a.uuid === settings.get().account);
    if (settings.get().account && !cur) settings.set((x) => ({ ...x, account: "", accountName: "" }));
    else if (cur && cur.name !== settings.get().accountName) settings.set((x) => ({ ...x, accountName: cur.name }));
    t.authReady().then(setReady).catch(() => setReady(false));
  }, []);
  useEffect(() => { reload().catch(() => undefined); }, [reload, s.msClientId]);

  async function login() {
    setBusy(true); setErr(""); setCode(null);
    const t = await import("../lib/tauri");
    const un = await t.onDeviceCode((c) => setCode(c));
    try {
      const a = await t.msLogin();
      settings.set((x) => ({ ...x, account: a.uuid, accountName: a.name }));
      log("i", `Microsoft hesabı eklendi: ${a.name}`);
      await reload();
    } catch (e) { setErr(String(e)); log("e", `Hesap girişi: ${e}`); }
    finally { un(); setBusy(false); setCode(null); }
  }
  async function openLink() { if (code) { const { openUrl } = await import("@tauri-apps/plugin-opener"); await openUrl(code.verification_uri); } }
  async function remove(a: AccountMeta) {
    try { const t = await import("../lib/tauri"); await t.removeAccount(a.uuid); log("i", `${a.name} hesabı kaldırıldı.`); await reload(); } catch (e) { setErr(String(e)); }
  }

  return (
    <div className="stack" style={{ gap: 18 }}>
      <PageHead title="Hesap ve skin" desc="Oyunu başlatmak için Minecraft: Java Edition lisanslı bir Microsoft hesabı gerekir." />
      {!isDesktop && <DesktopNote />}
      {err && <div className="note err">{err}</div>}

      {accounts.length > 0 && (
        <div className="stack">
          {accounts.map((a) => (
            <div key={a.uuid} className="card row">
              <Head url={a.skin_url} />
              <div style={{ flex: 1 }}><h3>{a.name}</h3><div className="row wrap" style={{ marginTop: 6 }}><span className="chip ok">Java Edition lisanslı</span>{s.account === a.uuid && <span className="chip on">Seçili</span>}</div></div>
              <button className="btn sm" disabled={s.account === a.uuid} onClick={() => settings.set((x) => ({ ...x, account: a.uuid, accountName: a.name }))}>Seç</button>
              <button className="btn sm danger" onClick={() => remove(a)}>Çıkış</button>
            </div>))}
        </div>
      )}

      <div className="card stack">
        <h2>Microsoft hesabı ekle</h2>
        {accounts.length === 0 && <Empty title="Hesap eklenmedi">Giriş yapmadan oyun başlatılmaz. Demo modu otomatik açılmaz.</Empty>}
        <div className="field">
          <label htmlFor="cid">Azure uygulama (istemci) kimliği</label>
          <input id="cid" className="input" value={s.msClientId} onChange={(e) => settings.set((x) => ({ ...x, msClientId: e.target.value }))} placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" autoComplete="off" spellCheck={false} />
          <p className="muted" style={{ fontSize: 13 }}>Kendi Azure uygulamanı kaydetmelisin (Yalnızca kişisel Microsoft hesapları, Kamusal istemci akışları: Evet). Yeni uygulama, Mojang tarafından onaylanana kadar giriş 403 verir: <span className="selectable">aka.ms/mce-reviewappid</span>. Resmî Minecraft Launcher'ın kimliği kullanılamaz.</p>
        </div>
        {code ? (
          <div className="stack">
            <p>Tarayıcıda şu kodu gir:</p>
            <div className="code selectable" aria-live="polite">{code.user_code}</div>
            <div className="row wrap">
              <button className="btn primary" onClick={openLink}>Microsoft sayfasını aç</button>
              <button className="btn" onClick={() => navigator.clipboard.writeText(code.user_code)}>Kodu kopyala</button>
              <button className="btn danger" onClick={async () => (await import("../lib/tauri")).msLoginCancel()}>İptal</button>
            </div>
            <p className="muted" style={{ fontSize: 13 }}>Onayı bekliyorum… Giriş bitince hesabın burada görünür.</p>
          </div>
        ) : (
          <div className="row"><button className="btn primary" disabled={!isDesktop || busy || !ready} onClick={login}>{busy ? "Doğrulanıyor…" : "Microsoft ile giriş yap"}</button>
            {isDesktop && !ready && <span className="muted" style={{ fontSize: 13 }}>Önce geçerli bir Azure uygulama kimliği gir.</span>}</div>
        )}
      </div>
    </div>
  );
}
