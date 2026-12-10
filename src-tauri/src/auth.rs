//! Microsoft hesabı -> Xbox Live -> XSTS -> Minecraft Services (resmî yöntem, cihaz kodu akışı).
//! Güvenlik: yenileme jetonu yalnızca işletim sisteminin güvenli deposunda; erişim jetonu yalnızca bellekte;
//! hiçbir jeton günlüğe, arayüze veya diske düz metin olarak yazılmaz.
use crate::error::{msg, Error, Result};
use crate::launch::Account;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SCOPE: &str = "XboxLive.signin offline_access";
pub const KEYRING_SERVICE: &str = "TurkiyeCraftLauncher";
pub const SIGN_IN_AGAIN: &str = "Oturum süresi doldu veya geçersiz. Hesap sayfasından yeniden giriş yap.";
pub const LOGIN_CANCELLED: &str = "Giriş iptal edildi.";
pub const NO_LICENSE: &str = "Bu Microsoft hesabında Minecraft: Java Edition lisansı bulunamadı. Oyunu satın almadıysan minecraft.net adresinden alabilirsin; Xbox Game Pass kullanıyorsan önce resmî Minecraft Launcher ile bir kez giriş yapıp oyun profilini oluştur. Lisans yokken oyun başlatılmaz.";
const CLIENT_ID_HELP: &str = "Microsoft girişi için bir Azure uygulama kimliği gerekir. Azure portalında (Uygulama kayıtları) 'Yalnızca kişisel Microsoft hesapları' ve 'Kamusal istemci akışlarına izin ver: Evet' ile bir uygulama kaydedip 'Uygulama (istemci) kimliği'ni Hesap sayfasına gir. Yeni uygulamayı Mojang'a onaylatman da gerekir (https://aka.ms/mce-reviewappid).";

pub struct Endpoints { pub devicecode: String, pub token: String, pub xbl: String, pub xsts: String, pub mc_login: String, pub profile: String }
impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            devicecode: "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode".into(),
            token: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
            xbl: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            mc_login: "https://api.minecraftservices.com/authentication/login_with_xbox".into(),
            profile: "https://api.minecraftservices.com/minecraft/profile".into(),
        }
    }
}

fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// Azure uygulama kimliği: Ayarlar'daki değer, yoksa derleme sırasında verilen `TRL_MS_CLIENT_ID`. Uydurma/varsayılan kimlik yoktur.
pub fn resolve_client_id(setting: Option<&str>) -> Result<String> {
    let v = setting.map(str::trim).filter(|s| !s.is_empty()).or(option_env!("TRL_MS_CLIENT_ID").filter(|v| !v.is_empty())); // CI gizli değişkeni tanımsızsa boş gelir
    match v {
        None => msg(CLIENT_ID_HELP),
        Some(id) if is_guid(id) => Ok(id.to_string()),
        Some(_) => msg("Azure uygulama kimliği geçersiz görünüyor. 'Uygulama (istemci) kimliği' 36 karakterlik bir GUID'dir (xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx)."),
    }
}

/// Tarayıcıda açılacak doğrulama adresi yalnızca Microsoft'a ait HTTPS adresi olabilir.
pub fn safe_verification_uri(u: &str) -> Result<()> {
    let host = u.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
    if ["www.microsoft.com", "microsoft.com", "login.microsoftonline.com", "login.live.com", "aka.ms"].contains(&host) { Ok(()) } else { msg("Microsoft'tan beklenmeyen bir doğrulama adresi geldi; güvenlik için reddedildi.") }
}

// ---------- güvenli depo ----------
pub trait Backend: Send + Sync {
    fn set(&self, key: &str, val: &str) -> Result<()>;
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
}

/// Windows Kimlik Bilgisi Yöneticisi ~2.5 KB üstünü kabul etmez; Microsoft yenileme jetonları büyük olabilir. Bu yüzden parçalanır.
pub struct Vault { backend: Box<dyn Backend> }
const CHUNK: usize = 700;
impl Vault {
    pub fn new(backend: Box<dyn Backend>) -> Self { Vault { backend } }
    pub fn save(&self, id: &str, secret: &str) -> Result<()> {
        self.delete(id)?;
        let chars: Vec<char> = secret.chars().collect();
        let chunks: Vec<String> = chars.chunks(CHUNK).map(|c| c.iter().collect()).collect();
        for (i, c) in chunks.iter().enumerate() { self.backend.set(&format!("{id}#{i}"), c)?; }
        self.backend.set(&format!("{id}#n"), &chunks.len().to_string()) // sayaç en son: yarım yazım "yok" sayılır
    }
    pub fn load(&self, id: &str) -> Result<Option<String>> {
        let Some(n) = self.backend.get(&format!("{id}#n"))? else { return Ok(None) };
        let Ok(n) = n.parse::<usize>() else { return Ok(None) };
        let mut s = String::new();
        for i in 0..n { match self.backend.get(&format!("{id}#{i}"))? { Some(c) => s.push_str(&c), None => return Ok(None) } }
        Ok(Some(s))
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        if let Some(n) = self.backend.get(&format!("{id}#n"))? {
            for i in 0..n.parse::<usize>().unwrap_or(0) { self.backend.delete(&format!("{id}#{i}"))?; }
            self.backend.delete(&format!("{id}#n"))?;
        }
        Ok(())
    }
}

pub struct KeyringBackend;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod kr {
    use super::*;
    fn kerr(e: keyring::Error) -> Error { Error::Msg(format!("Hesap bilgisi işletim sisteminin güvenli deposuna yazılamadı/okunamadı (Windows'ta Kimlik Bilgisi Yöneticisi): {e}")) }
    impl Backend for KeyringBackend {
        fn set(&self, k: &str, v: &str) -> Result<()> { keyring::Entry::new(KEYRING_SERVICE, k).map_err(kerr)?.set_password(v).map_err(kerr) }
        fn get(&self, k: &str) -> Result<Option<String>> {
            match keyring::Entry::new(KEYRING_SERVICE, k).map_err(kerr)?.get_password() { Ok(p) => Ok(Some(p)), Err(keyring::Error::NoEntry) => Ok(None), Err(e) => Err(kerr(e)) }
        }
        fn delete(&self, k: &str) -> Result<()> {
            match keyring::Entry::new(KEYRING_SERVICE, k).map_err(kerr)?.delete_credential() { Ok(()) | Err(keyring::Error::NoEntry) => Ok(()), Err(e) => Err(kerr(e)) }
        }
    }
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
impl Backend for KeyringBackend {
    fn set(&self, _: &str, _: &str) -> Result<()> { msg("Bu platformda güvenli hesap deposu yok.") }
    fn get(&self, _: &str) -> Result<Option<String>> { msg("Bu platformda güvenli hesap deposu yok.") }
    fn delete(&self, _: &str) -> Result<()> { msg("Bu platformda güvenli hesap deposu yok.") }
}

// ---------- hesap bilgileri (jeton içermez) ----------
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountMeta { pub uuid: String, pub name: String, pub skin_url: Option<String>, pub skin_variant: Option<String> }

fn accounts_path(root: &Path) -> PathBuf { root.join("accounts.json") }
pub fn read_accounts(root: &Path) -> Vec<AccountMeta> { std::fs::read(accounts_path(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn write_accounts(root: &Path, a: &[AccountMeta]) -> Result<()> {
    std::fs::create_dir_all(root)?;
    let tmp = root.join("accounts.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(a)?)?;
    std::fs::rename(tmp, accounts_path(root))?;
    Ok(())
}
fn upsert(root: &Path, m: &AccountMeta) -> Result<()> {
    let mut a = read_accounts(root);
    match a.iter_mut().find(|x| x.uuid == m.uuid) { Some(x) => *x = m.clone(), None => a.push(m.clone()) }
    write_accounts(root, &a)
}

pub struct AuthState { pub vault: Vault, sessions: Mutex<HashMap<String, (String, Instant)>>, cancel: Mutex<Arc<AtomicBool>> }
impl AuthState {
    pub fn new(vault: Vault) -> Self { AuthState { vault, sessions: Mutex::new(HashMap::new()), cancel: Mutex::new(Arc::new(AtomicBool::new(false))) } }
    pub fn begin_login(&self) -> Arc<AtomicBool> { let f = Arc::new(AtomicBool::new(false)); *self.cancel.lock().unwrap() = f.clone(); f }
    pub fn cancel_login(&self) { self.cancel.lock().unwrap().store(true, Ordering::Relaxed); }
    fn cache(&self, uuid: &str, token: String, expires_in: u64) { self.sessions.lock().unwrap().insert(uuid.into(), (token, Instant::now() + Duration::from_secs(expires_in))); }
    fn cached(&self, uuid: &str) -> Option<String> {
        self.sessions.lock().unwrap().get(uuid).filter(|(_, exp)| *exp > Instant::now() + Duration::from_secs(300)).map(|(t, _)| t.clone())
    }
}

pub fn remove_account(root: &Path, auth: &AuthState, uuid: &str) -> Result<()> {
    auth.vault.delete(uuid)?;
    auth.sessions.lock().unwrap().remove(uuid);
    let a: Vec<AccountMeta> = read_accounts(root).into_iter().filter(|x| x.uuid != uuid).collect();
    write_accounts(root, &a)
}

// ---------- ağ adımları ----------
pub struct MsTokens { access: String, refresh: Option<String> }
pub struct DeviceCode { pub device_code: String, pub user_code: String, pub verification_uri: String, pub expires_in: u64, pub interval: u64 }

async fn json_of(resp: reqwest::Response) -> (u16, serde_json::Value) {
    let st = resp.status().as_u16();
    (st, resp.json().await.unwrap_or(serde_json::Value::Null)) // gövde asla hata iletisine eklenmez (jeton içerebilir)
}
async fn post_json(c: &reqwest::Client, url: &str, body: &serde_json::Value) -> Result<(u16, serde_json::Value)> {
    Ok(json_of(c.post(url).header("Accept", "application/json").header("x-xbl-contract-version", "1").json(body).send().await?).await)
}
fn s(v: &serde_json::Value, k: &str) -> Option<String> { v.get(k).and_then(|x| x.as_str()).map(String::from) }

fn aad_message(v: &serde_json::Value) -> String {
    let d = s(v, "error_description").unwrap_or_default();
    if d.contains("AADSTS700016") { return "Azure uygulama kimliği bulunamadı. Kimliği Azure portalından doğru kopyaladığından emin ol.".into(); }
    if d.contains("AADSTS7000218") || d.contains("AADSTS70002") { return "Azure uygulamasında 'Kamusal istemci akışlarına izin ver' kapalı. Azure portalı → Kimlik doğrulama → bu seçeneği 'Evet' yap.".into(); }
    if d.contains("AADSTS70011") { return "Azure uygulaması 'XboxLive.signin' iznini veya kişisel hesapları desteklemiyor. Uygulamayı 'Yalnızca kişisel Microsoft hesapları' olarak kaydet.".into(); }
    format!("Microsoft girişi başlatılamadı ({}).", s(v, "error").unwrap_or_else(|| "bilinmeyen hata".into()))
}

pub async fn start_device_code(c: &reqwest::Client, ep: &Endpoints, client_id: &str) -> Result<DeviceCode> {
    let (st, v) = json_of(c.post(&ep.devicecode).form(&[("client_id", client_id), ("scope", SCOPE)]).send().await?).await;
    if st != 200 { return msg(aad_message(&v)); }
    let (Some(device_code), Some(user_code), Some(verification_uri)) = (s(&v, "device_code"), s(&v, "user_code"), s(&v, "verification_uri")) else { return msg("Microsoft'tan beklenmeyen bir yanıt geldi.") };
    Ok(DeviceCode { device_code, user_code, verification_uri, expires_in: v["expires_in"].as_u64().unwrap_or(900), interval: v["interval"].as_u64().unwrap_or(5) })
}

async fn sleep_cancellable(d: Duration, cancel: &AtomicBool) {
    let end = Instant::now() + d;
    while Instant::now() < end && !cancel.load(Ordering::Relaxed) { tokio::time::sleep(Duration::from_millis(100).min(end - Instant::now())).await; }
}

/// Kullanıcı tarayıcıda kodu onaylayana kadar bekler. `floor`: en kısa sorgu aralığı (testte 0).
pub async fn poll_token(c: &reqwest::Client, ep: &Endpoints, client_id: &str, dc: &DeviceCode, cancel: &AtomicBool, floor: Duration) -> Result<MsTokens> {
    let deadline = Instant::now() + Duration::from_secs(dc.expires_in);
    let mut interval = Duration::from_secs(dc.interval).max(floor);
    loop {
        sleep_cancellable(interval, cancel).await;
        if cancel.load(Ordering::Relaxed) { return msg(LOGIN_CANCELLED); }
        if Instant::now() > deadline { return msg("Giriş kodunun süresi doldu. Yeniden dene."); }
        let (st, v) = json_of(c.post(&ep.token).form(&[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", client_id), ("device_code", dc.device_code.as_str())]).send().await?).await;
        if st == 200 {
            return match s(&v, "access_token") { Some(access) => Ok(MsTokens { access, refresh: s(&v, "refresh_token") }), None => msg("Microsoft'tan beklenmeyen bir yanıt geldi.") };
        }
        match s(&v, "error").as_deref() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += Duration::from_secs(5),
            Some("authorization_declined") => return msg("Giriş Microsoft tarafında reddedildi."),
            Some("expired_token") | Some("bad_verification_code") => return msg("Giriş kodunun süresi doldu. Yeniden dene."),
            _ => return msg(aad_message(&v)),
        }
    }
}

pub async fn refresh_ms(c: &reqwest::Client, ep: &Endpoints, client_id: &str, refresh: &str) -> Result<MsTokens> {
    let (st, v) = json_of(c.post(&ep.token).form(&[("grant_type", "refresh_token"), ("client_id", client_id), ("refresh_token", refresh), ("scope", SCOPE)]).send().await?).await;
    if st == 200 { if let Some(access) = s(&v, "access_token") { return Ok(MsTokens { access, refresh: s(&v, "refresh_token") }); } }
    if s(&v, "error").as_deref() == Some("invalid_grant") || st == 400 || st == 401 { return msg(SIGN_IN_AGAIN); }
    msg(format!("Microsoft oturumu yenilenemedi (HTTP {st}). İnternet bağlantını kontrol edip tekrar dene."))
}

fn xerr_message(code: u64) -> String {
    match code {
        2148916233 => "Bu Microsoft hesabının Xbox profili yok. xbox.com adresinden ücretsiz bir Xbox profili oluşturup tekrar dene.".into(),
        2148916235 => "Xbox Live, bulunduğun ülkede/bölgede kullanılamıyor; bu hesapla giriş yapılamaz.".into(),
        2148916236 | 2148916237 => "Bu hesap için Xbox'ta yaş/yetişkin doğrulaması gerekiyor. xbox.com üzerinden doğrulamayı tamamla.".into(),
        2148916238 => "Bu hesap bir çocuk hesabı. Giriş yapabilmesi için aile (Microsoft Family) grubuna eklenmesi ve ebeveyn izni gerekiyor.".into(),
        n => format!("Xbox doğrulaması başarısız oldu (XErr {n})."),
    }
}

/// Microsoft erişim jetonu -> Xbox Live -> XSTS -> Minecraft `identityToken`.
pub async fn xbox_identity(c: &reqwest::Client, ep: &Endpoints, ms_access: &str) -> Result<String> {
    let (st, v) = post_json(c, &ep.xbl, &json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={ms_access}")},"RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"})).await?;
    let Some(xbl) = (st == 200).then(|| s(&v, "Token")).flatten() else { return msg(format!("Xbox Live kimlik doğrulaması başarısız oldu (HTTP {st}).")) };
    let (st, v) = post_json(c, &ep.xsts, &json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[xbl]},"RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"})).await?;
    if st == 401 { return msg(xerr_message(v["XErr"].as_u64().unwrap_or(0))); }
    let (Some(xsts), Some(uhs)) = (s(&v, "Token"), v["DisplayClaims"]["xui"][0]["uhs"].as_str().map(String::from)) else { return msg(format!("XSTS doğrulaması başarısız oldu (HTTP {st}).")) };
    if st != 200 { return msg(format!("XSTS doğrulaması başarısız oldu (HTTP {st}).")); }
    Ok(format!("XBL3.0 x={uhs};{xsts}"))
}

pub async fn minecraft_login(c: &reqwest::Client, ep: &Endpoints, identity: &str) -> Result<(String, u64)> {
    let (st, v) = post_json(c, &ep.mc_login, &json!({ "identityToken": identity })).await?;
    match st {
        200 => match s(&v, "access_token") { Some(t) => Ok((t, v["expires_in"].as_u64().unwrap_or(3600))), None => msg("Minecraft hizmetlerinden beklenmeyen bir yanıt geldi.") },
        403 => msg("Azure uygulama kimliğin Mojang tarafından henüz onaylanmamış (HTTP 403, 'Invalid app registration'). https://aka.ms/mce-reviewappid adresinden başvurup onayı beklemen gerekir; onay günler-haftalar sürebilir."),
        429 => msg("Minecraft hizmetleri çok fazla istek aldı. Biraz bekleyip tekrar dene."),
        n => msg(format!("Minecraft girişi başarısız oldu (HTTP {n}).")),
    }
}

pub struct Profile { pub id: String, pub name: String, pub skin_url: Option<String>, pub skin_variant: Option<String> }

fn safe_skin_url(u: &str) -> Option<String> {
    let https = u.strip_prefix("http://").map(|r| format!("https://{r}")).unwrap_or_else(|| u.to_string());
    https.starts_with("https://textures.minecraft.net/").then_some(https)
}

/// `None` = bu hesapta Java Edition profili/lisansı yok (HTTP 404).
pub async fn fetch_profile(c: &reqwest::Client, ep: &Endpoints, mc_token: &str) -> Result<Option<Profile>> {
    let (st, v) = json_of(c.get(&ep.profile).bearer_auth(mc_token).send().await?).await;
    match st {
        200 => {
            let (Some(id), Some(name)) = (s(&v, "id"), s(&v, "name")) else { return msg("Minecraft profili okunamadı.") };
            let skin = v["skins"].as_array().and_then(|a| a.iter().find(|x| x["state"] == "ACTIVE").or_else(|| a.first())).cloned();
            Ok(Some(Profile { id, name, skin_url: skin.as_ref().and_then(|x| x["url"].as_str()).and_then(safe_skin_url), skin_variant: skin.as_ref().and_then(|x| x["variant"].as_str()).map(String::from) }))
        }
        404 => Ok(None),
        401 => msg(SIGN_IN_AGAIN),
        n => msg(format!("Minecraft profili alınamadı (HTTP {n}).")),
    }
}

async fn mc_session(c: &reqwest::Client, ep: &Endpoints, ms: &MsTokens) -> Result<(String, u64, Option<Profile>)> {
    let identity = xbox_identity(c, ep, &ms.access).await?;
    let (token, exp) = minecraft_login(c, ep, &identity).await?;
    let profile = fetch_profile(c, ep, &token).await?;
    Ok((token, exp, profile))
}

fn meta_of(p: &Profile) -> AccountMeta { AccountMeta { uuid: p.id.clone(), name: p.name.clone(), skin_url: p.skin_url.clone(), skin_variant: p.skin_variant.clone() } }

/// Tam giriş: kod al -> kullanıcı onaylar -> Xbox/XSTS/Minecraft -> lisans (profil) kontrolü -> güvenli depoya kaydet.
/// Lisans yoksa hiçbir şey kaydedilmez ve açık bir hata döner.
pub async fn login_device(c: &reqwest::Client, ep: &Endpoints, client_id: &str, root: &Path, auth: &AuthState, on_code: impl FnOnce(&DeviceCode), floor: Duration) -> Result<AccountMeta> {
    let cancel = auth.begin_login();
    let dc = start_device_code(c, ep, client_id).await?;
    safe_verification_uri(&dc.verification_uri)?;
    on_code(&dc);
    let ms = poll_token(c, ep, client_id, &dc, &cancel, floor).await?;
    let (token, exp, profile) = mc_session(c, ep, &ms).await?;
    let Some(p) = profile else { return msg(NO_LICENSE) };
    let Some(refresh) = &ms.refresh else { return msg("Microsoft yenileme jetonu vermedi; oturum kalıcı olamaz. Azure uygulamasında 'offline_access' izni olduğundan emin ol.") };
    auth.vault.save(&p.id, refresh)?;
    let meta = meta_of(&p);
    upsert(root, &meta)?;
    auth.cache(&p.id, token, exp);
    Ok(meta)
}

/// Başlatma için geçerli Minecraft erişim jetonunu döndürür; gerekirse sessizce yeniler. Lisans yoksa/oturum bittiyse açık hata verir.
pub async fn session_for_launch(c: &reqwest::Client, ep: &Endpoints, client_id: &str, root: &Path, auth: &AuthState, uuid: &str) -> Result<Account> {
    let Some(meta) = read_accounts(root).into_iter().find(|a| a.uuid == uuid) else { return msg("Seçili hesap bulunamadı. Hesap sayfasından yeniden giriş yap.") };
    if let Some(t) = auth.cached(uuid) { return Ok(Account { name: meta.name, uuid: meta.uuid, access_token: t }); }
    let Some(refresh) = auth.vault.load(uuid)? else { return msg(SIGN_IN_AGAIN) };
    let ms = refresh_ms(c, ep, client_id, &refresh).await?;
    if let Some(new) = &ms.refresh { auth.vault.save(uuid, new)?; } // Microsoft jetonu döndürür: eskisi geçersizleşir
    let (token, exp, profile) = mc_session(c, ep, &ms).await?;
    let Some(p) = profile else { return msg(NO_LICENSE) };
    if p.id != uuid { return msg("Oturum başka bir Minecraft hesabına ait çıktı. Hesabı kaldırıp yeniden giriş yap."); }
    let fresh = meta_of(&p);
    if fresh != meta { upsert(root, &fresh)?; }
    auth.cache(uuid, token.clone(), exp);
    Ok(Account { name: p.name, uuid: p.id, access_token: token })
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// (yöntem, yol, başlıklar, gövde) -> (durum, gövde)
    type Handler = Arc<dyn Fn(&str, &str, &str, &str) -> (u16, String) + Send + Sync>;
    type Log = Arc<Mutex<Vec<String>>>;

    async fn serve(h: Handler) -> (String, Log) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log: Log = Arc::new(Mutex::new(vec![])); let log2 = log.clone();
        tokio::spawn(async move { loop {
            let (mut sock, _) = l.accept().await.unwrap(); let h = h.clone(); let log = log2.clone();
            tokio::spawn(async move {
                let mut data = Vec::new(); let mut buf = [0u8; 4096];
                let (head_end, clen) = loop {
                    let n = sock.read(&mut buf).await.unwrap_or(0); if n == 0 { return; }
                    data.extend_from_slice(&buf[..n]);
                    if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..i]).to_lowercase();
                        let cl = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                        break (i + 4, cl);
                    }
                };
                while data.len() < head_end + clen { let n = sock.read(&mut buf).await.unwrap_or(0); if n == 0 { break; } data.extend_from_slice(&buf[..n]); }
                let head = String::from_utf8_lossy(&data[..head_end]).to_string();
                let body = String::from_utf8_lossy(&data[head_end..]).to_string();
                let first = head.lines().next().unwrap_or("").to_string();
                let mut it = first.split_whitespace(); let (m, path) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                log.lock().unwrap().push(path.to_string());
                let (code, out) = h(m, path, &head.to_lowercase(), &body);
                let _ = sock.write_all(format!("HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).as_bytes()).await;
            });
        }});
        (base, log)
    }
    fn ep(b: &str) -> Endpoints { Endpoints { devicecode: format!("{b}/devicecode"), token: format!("{b}/token"), xbl: format!("{b}/xbl"), xsts: format!("{b}/xsts"), mc_login: format!("{b}/mclogin"), profile: format!("{b}/profile") } }
    const UUID: &str = "0123456789abcdef0123456789abcdef";
    const CID: &str = "11111111-2222-3333-4444-555555555555";

    #[derive(Clone)]
    struct Mode { pending: usize, profile: u16, xsts: (u16, &'static str), mclogin: u16, refresh_ok: bool, token_err: Option<&'static str> }
    impl Default for Mode { fn default() -> Self { Mode { pending: 2, profile: 200, xsts: (200, ""), mclogin: 200, refresh_ok: true, token_err: None } } }

    fn happy(m: Mode) -> Handler {
        let polls = Arc::new(AtomicUsize::new(0));
        Arc::new(move |_meth, path, head, body| match path {
            "/devicecode" => (200, r#"{"device_code":"DC","user_code":"ABCD1234","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":0}"#.into()),
            "/token" => {
                if let Some(e) = m.token_err { return (400, format!(r#"{{"error":"{e}","error_description":"AADSTS-test"}}"#)); }
                if body.contains("grant_type=refresh_token") {
                    return if m.refresh_ok && body.contains("refresh_token=MSRT") { (200, r#"{"access_token":"MSAT2","refresh_token":"MSRT2"}"#.into()) } else { (400, r#"{"error":"invalid_grant"}"#.into()) };
                }
                if polls.fetch_add(1, Ordering::SeqCst) < m.pending { (400, r#"{"error":"authorization_pending"}"#.into()) } else { (200, r#"{"access_token":"MSAT","refresh_token":"MSRT"}"#.into()) }
            }
            "/xbl" => if body.contains("d=MSAT") { (200, r#"{"Token":"XBLT","DisplayClaims":{"xui":[{"uhs":"UHS"}]}}"#.into()) } else { (400, "{}".into()) },
            "/xsts" => if m.xsts.0 == 200 { (200, r#"{"Token":"XSTST","DisplayClaims":{"xui":[{"uhs":"UHS"}]}}"#.into()) } else { (m.xsts.0, m.xsts.1.into()) },
            "/mclogin" => if m.mclogin != 200 { (m.mclogin, "{}".into()) } else if body.contains("XBL3.0 x=UHS;XSTST") { (200, r#"{"access_token":"MCAT","expires_in":86400}"#.into()) } else { (400, "{}".into()) },
            "/profile" => if m.profile == 404 { (404, r#"{"path":"/minecraft/profile","errorType":"NOT_FOUND"}"#.into()) }
                else if head.contains("authorization: bearer mcat") { (200, format!(r#"{{"id":"{UUID}","name":"TestOyuncu","skins":[{{"state":"ACTIVE","url":"http://textures.minecraft.net/texture/abc","variant":"CLASSIC"}}]}}"#)) } else { (401, "{}".into()) },
            _ => (404, String::new()),
        })
    }

    #[derive(Clone)]
    struct Mem { m: Arc<Mutex<HashMap<String, String>>>, limit: usize }
    impl Mem { fn new(limit: usize) -> Self { Mem { m: Arc::new(Mutex::new(HashMap::new())), limit } } }
    impl Backend for Mem {
        fn set(&self, k: &str, v: &str) -> Result<()> { if v.chars().count() > self.limit { return msg("depo sınırı aşıldı"); } self.m.lock().unwrap().insert(k.into(), v.into()); Ok(()) }
        fn get(&self, k: &str) -> Result<Option<String>> { Ok(self.m.lock().unwrap().get(k).cloned()) }
        fn delete(&self, k: &str) -> Result<()> { self.m.lock().unwrap().remove(k); Ok(()) }
    }
    fn tmp() -> PathBuf { std::env::temp_dir().join(format!("trl-auth-{}", uuid::Uuid::new_v4())) }
    fn state() -> (AuthState, Mem) { let mem = Mem::new(1000); (AuthState::new(Vault::new(Box::new(mem.clone()))), mem) }
    async fn login(base: &str, root: &Path, auth: &AuthState) -> Result<AccountMeta> {
        login_device(&reqwest::Client::new(), &ep(base), CID, root, auth, |_| {}, Duration::ZERO).await
    }

    #[tokio::test]
    async fn full_login_succeeds_stores_refresh_token_only_in_vault_and_checks_license() {
        let (base, log) = serve(happy(Mode::default())).await; let root = tmp(); let (auth, mem) = state();
        let mut got = String::new();
        let meta = login_device(&reqwest::Client::new(), &ep(&base), CID, &root, &auth, |dc| got = dc.user_code.clone(), Duration::ZERO).await.unwrap();
        assert_eq!(got, "ABCD1234");
        assert_eq!(meta, AccountMeta { uuid: UUID.into(), name: "TestOyuncu".into(), skin_url: Some("https://textures.minecraft.net/texture/abc".into()), skin_variant: Some("CLASSIC".into()) });
        let calls = log.lock().unwrap().clone();
        assert_eq!(calls.iter().filter(|c| *c == "/token").count(), 3, "2 bekleme + 1 başarılı sorgu");
        let pos = |p: &str| calls.iter().position(|c| c == p).unwrap();
        assert!(pos("/devicecode") < pos("/xbl") && pos("/xbl") < pos("/xsts") && pos("/xsts") < pos("/mclogin") && pos("/mclogin") < pos("/profile"), "{calls:?}");
        assert_eq!(auth.vault.load(UUID).unwrap().as_deref(), Some("MSRT"));
        let disk = std::fs::read_to_string(root.join("accounts.json")).unwrap();
        for secret in ["MSRT", "MCAT", "MSAT", "XSTST"] { assert!(!disk.contains(secret), "{secret} diske yazılmamalı"); }
        assert!(!mem.m.lock().unwrap().values().any(|v| v == "MCAT"), "erişim jetonu depoya yazılmamalı (yalnızca bellek)");
        assert_eq!(read_accounts(&root).len(), 1);
    }

    #[tokio::test]
    async fn launch_session_is_cached_then_refreshed_with_token_rotation() {
        let (base, log) = serve(happy(Mode::default())).await; let root = tmp(); let (auth, _m) = state(); let c = reqwest::Client::new();
        login(&base, &root, &auth).await.unwrap();
        let n = log.lock().unwrap().len();
        let a = session_for_launch(&c, &ep(&base), CID, &root, &auth, UUID).await.unwrap();
        assert_eq!((a.name.as_str(), a.access_token.as_str()), ("TestOyuncu", "MCAT"));
        assert_eq!(log.lock().unwrap().len(), n, "geçerli oturum varsa ağa gidilmemeli");
        auth.sessions.lock().unwrap().clear(); // oturum süresi doldu
        let b = session_for_launch(&c, &ep(&base), CID, &root, &auth, UUID).await.unwrap();
        assert_eq!(b.access_token, "MCAT");
        assert!(log.lock().unwrap().len() > n);
        assert_eq!(auth.vault.load(UUID).unwrap().as_deref(), Some("MSRT2"), "yenileme jetonu döndürülmeli ve kaydedilmeli");
    }

    #[tokio::test]
    async fn expired_refresh_token_asks_to_sign_in_again_and_unknown_account_is_rejected() {
        let (base, _l) = serve(happy(Mode { refresh_ok: false, ..Mode::default() })).await; let root = tmp(); let (auth, _m) = state(); let c = reqwest::Client::new();
        login(&base, &root, &auth).await.unwrap(); auth.sessions.lock().unwrap().clear();
        assert_eq!(session_for_launch(&c, &ep(&base), CID, &root, &auth, UUID).await.err().unwrap().to_string(), SIGN_IN_AGAIN);
        assert!(session_for_launch(&c, &ep(&base), CID, &root, &auth, "yok").await.err().unwrap().to_string().contains("bulunamadı"));
        auth.vault.delete(UUID).unwrap();
        assert_eq!(session_for_launch(&c, &ep(&base), CID, &root, &auth, UUID).await.err().unwrap().to_string(), SIGN_IN_AGAIN);
    }

    #[tokio::test]
    async fn account_without_java_license_is_reported_and_nothing_is_stored() {
        let (base, _l) = serve(happy(Mode { profile: 404, ..Mode::default() })).await; let root = tmp(); let (auth, mem) = state();
        let e = login(&base, &root, &auth).await.err().unwrap().to_string();
        assert_eq!(e, NO_LICENSE);
        assert!(e.contains("lisans") && e.contains("başlatılmaz"));
        assert!(!root.join("accounts.json").exists() && mem.m.lock().unwrap().is_empty(), "lisanssız hesap kaydedilmemeli");
    }

    #[tokio::test]
    async fn xsts_errors_have_turkish_messages_and_leak_no_tokens() {
        for (code, needle) in [(2148916233u64, "Xbox profili yok"), (2148916235, "ülkede"), (2148916236, "doğrulama"), (2148916238, "aile"), (2148916999, "XErr 2148916999")] {
            let body: &'static str = Box::leak(format!(r#"{{"XErr":{code},"Message":"","Redirect":"x"}}"#).into_boxed_str());
            let (base, _l) = serve(happy(Mode { xsts: (401, body), ..Mode::default() })).await;
            let e = login(&base, &tmp(), &state().0).await.err().unwrap().to_string();
            assert!(e.contains(needle), "{code}: {e}");
            for secret in ["MSAT", "MSRT", "XBLT"] { assert!(!e.contains(secret)); }
        }
    }

    #[tokio::test]
    async fn unapproved_azure_app_gets_a_clear_mojang_approval_message() {
        let (base, _l) = serve(happy(Mode { mclogin: 403, ..Mode::default() })).await;
        let e = login(&base, &tmp(), &state().0).await.err().unwrap().to_string();
        assert!(e.contains("Mojang") && e.contains("onaylanmamış") && e.contains("403"), "{e}");
    }

    #[tokio::test]
    async fn device_flow_declined_expired_cancelled_and_misconfigured() {
        for (err, needle) in [("authorization_declined", "reddedildi"), ("expired_token", "süresi doldu")] {
            let (base, _l) = serve(happy(Mode { token_err: Some(err), ..Mode::default() })).await;
            assert!(login(&base, &tmp(), &state().0).await.err().unwrap().to_string().contains(needle), "{err}");
        }
        // iptal: bekleme döngüsü kullanıcı iptal edince hemen çıkar
        let (base, _l) = serve(happy(Mode { pending: usize::MAX, ..Mode::default() })).await; let (auth, _m) = state(); let root = tmp(); let b2 = base.clone();
        let auth = Arc::new(auth); let a2 = auth.clone();
        let t = tokio::spawn(async move { login_device(&reqwest::Client::new(), &ep(&b2), CID, &root, &a2, |_| {}, Duration::ZERO).await });
        tokio::time::sleep(Duration::from_millis(300)).await; auth.cancel_login();
        assert_eq!(t.await.unwrap().err().unwrap().to_string(), LOGIN_CANCELLED);
        // yanlış Azure ayarı mesajları
        for (desc, needle) in [("AADSTS700016", "kimliği bulunamadı"), ("AADSTS7000218", "Kamusal istemci")] {
            let h: Handler = Arc::new(move |_, _, _, _| (400, format!(r#"{{"error":"invalid_request","error_description":"{desc}: x"}}"#)));
            let (base, _l) = serve(h).await;
            assert!(start_device_code(&reqwest::Client::new(), &ep(&base), CID).await.err().unwrap().to_string().contains(needle), "{desc}");
        }
    }

    #[test]
    fn vault_chunks_tokens_beyond_the_windows_credential_limit_and_leaves_no_stale_parts() {
        let mem = Mem::new(1000); let v = Vault::new(Box::new(mem.clone()));
        let big: String = (0..3000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        assert!(mem.set("direkt", &big).is_err(), "parçalamadan 3000 karakter sığmaz (Windows sınırını temsil eder)");
        v.save("u", &big).unwrap();
        assert_eq!(v.load("u").unwrap().as_deref(), Some(big.as_str()));
        v.save("u", "kisa").unwrap();
        assert_eq!(v.load("u").unwrap().as_deref(), Some("kisa"));
        assert_eq!(mem.m.lock().unwrap().len(), 2, "eski parçalar kalmamalı (1 parça + sayaç)");
        v.delete("u").unwrap(); assert!(v.load("u").unwrap().is_none() && mem.m.lock().unwrap().is_empty());
        assert!(v.load("hic-yok").unwrap().is_none());
        mem.m.lock().unwrap().insert("x#n".into(), "3".into()); mem.m.lock().unwrap().insert("x#0".into(), "a".into()); // yarım yazım
        assert!(v.load("x").unwrap().is_none());
    }

    #[test]
    fn client_id_verification_uri_and_skin_url_validation() {
        assert!(resolve_client_id(Some(CID)).is_ok());
        assert!(resolve_client_id(Some(&format!("  {CID}  "))).is_ok(), "boşluklar kırpılır");
        for bad in ["abc", "11111111-2222-3333-4444-55555555555", "zzzzzzzz-2222-3333-4444-555555555555"] { assert!(resolve_client_id(Some(bad)).is_err(), "{bad}"); }
        if option_env!("TRL_MS_CLIENT_ID").filter(|v| !v.is_empty()).is_none() {
            let e = resolve_client_id(None).err().unwrap().to_string();
            assert!(e.contains("Azure") && e.contains("aka.ms/mce-reviewappid"), "{e}");
            assert!(resolve_client_id(Some("   ")).is_err());
        }
        assert!(safe_verification_uri("https://www.microsoft.com/link").is_ok());
        for bad in ["http://www.microsoft.com/link", "https://evil.example/link", "https://www.microsoft.com.evil.example/x", ""] { assert!(safe_verification_uri(bad).is_err(), "{bad}"); }
        assert_eq!(safe_skin_url("http://textures.minecraft.net/texture/a").as_deref(), Some("https://textures.minecraft.net/texture/a"));
        assert!(safe_skin_url("https://evil.example/texture/a").is_none());
    }

    #[tokio::test]
    async fn removing_an_account_clears_vault_session_and_listing() {
        let (base, _l) = serve(happy(Mode::default())).await; let root = tmp(); let (auth, mem) = state();
        login(&base, &root, &auth).await.unwrap();
        remove_account(&root, &auth, UUID).unwrap();
        assert!(read_accounts(&root).is_empty() && mem.m.lock().unwrap().is_empty() && auth.cached(UUID).is_none());
    }
}
