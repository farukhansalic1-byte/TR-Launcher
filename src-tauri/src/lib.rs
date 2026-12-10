mod download;
mod auth;
mod error;
mod install;
mod launch;
mod loaders;
mod mods;
mod news;
mod mojang;
mod runtime;

use error::{msg, Result};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

/// Modrinth ve diğer sunucular için tanımlayıcı User-Agent (yalnızca ASCII: HTTP başlığında güvenli).
const USER_AGENT: &str = concat!("TurkiyeCraft-Launcher/", env!("CARGO_PKG_VERSION"), " (https://github.com/farukhansalic1-byte/TR-Launcher)");

fn build_client() -> reqwest::Client {
    reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(std::time::Duration::from_secs(15)).build().expect("http istemcisi")
}

struct Http(reqwest::Client);
/// Çalışan indirme görevleri (iptal için).
#[derive(Default)]
struct Tasks(std::sync::Mutex<std::collections::HashMap<String, Arc<download::Progress>>>);

/// Taşınabilir mod: çalıştırılabilir dosyanın yanında `portable.txt` varsa tüm veri `<klasör>/data` altında tutulur.
/// Yoksa varsayılan klasör kullanılır. Bu işlev hiçbir dosyayı silmez veya taşımaz.
pub fn data_root(exe_dir: Option<&std::path::Path>, default: PathBuf) -> PathBuf {
    match exe_dir { Some(d) if d.join("portable.txt").exists() => d.join("data"), _ => default }
}

fn exe_dir() -> Option<PathBuf> { std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) }

/// Android'de uygulamaya özel veri klasörü (`setup` içinde bir kez doldurulur).
#[cfg(target_os = "android")]
static ANDROID_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn default_root() -> PathBuf {
    #[cfg(target_os = "android")]
    { if let Some(p) = ANDROID_ROOT.get() { return p.join("TurkiyeCraftLauncher"); } }
    let d = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("TurkiyeCraftLauncher");
    data_root(exe_dir().as_deref(), d)
}

fn root_dir(game_dir: &Option<String>) -> PathBuf {
    match game_dir.as_ref().filter(|s| !s.trim().is_empty()) {
        Some(d) => PathBuf::from(d),
        None => default_root(),
    }
}

#[derive(Serialize)]
struct SystemInfo { total_ram_mb: u64, os: &'static str, default_game_dir: String }

#[tauri::command]
fn system_info() -> SystemInfo {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    SystemInfo { total_ram_mb: sys.total_memory() / 1024 / 1024, os: mojang::os_name(), default_game_dir: root_dir(&None).to_string_lossy().to_string() }
}

#[tauri::command]
async fn get_manifest(http: State<'_, Http>, game_dir: Option<String>) -> Result<mojang::Manifest> {
    let cache = root_dir(&game_dir).join("version_manifest.json");
    match mojang::fetch_manifest(&http.0).await {
        Ok(m) => {
            if let Some(d) = cache.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(&cache, serde_json::to_vec(&m)?);
            Ok(m)
        }
        Err(e) => match std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            Some(m) => Ok(m), // çevrimdışı yedek
            None => Err(e),
        },
    }
}

#[tauri::command]
fn list_installed(game_dir: Option<String>) -> Vec<String> { install::list_installed(&root_dir(&game_dir)) }

#[tauri::command]
fn uninstall_version(id: String, game_dir: Option<String>) -> Result<()> { install::uninstall(&root_dir(&game_dir), &id) }

#[derive(Serialize, Clone)]
struct DlEvent { id: String, label: String, done: u64, total: u64, speed: f64, state: &'static str, error: Option<String> }

/// İlerleme olaylarını yayarak bir görevi çalıştırır.
async fn run_task<T, F, Fut>(app: &AppHandle, id: String, label: String, f: F) -> Result<T>
where F: FnOnce(Arc<download::Progress>) -> Fut, Fut: std::future::Future<Output = Result<T>> {
    let progress = Arc::new(download::Progress::default());
    app.state::<Tasks>().0.lock().unwrap().insert(id.clone(), progress.clone());
    let ev = |p: &download::Progress, speed: f64, state: &'static str, error: Option<String>| DlEvent { id: id.clone(), label: label.clone(), done: p.done.load(Ordering::Relaxed), total: p.total.load(Ordering::Relaxed), speed, state, error };
    let _ = app.emit("dl-progress", ev(&progress, 0.0, "active", None));
    let ticker = {
        let (app, p, id, label) = (app.clone(), progress.clone(), id.clone(), label.clone());
        tokio::spawn(async move {
            let mut last = 0u64;
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                let now = p.done.load(Ordering::Relaxed);
                let _ = app.emit("dl-progress", DlEvent { id: id.clone(), label: label.clone(), done: now, total: p.total.load(Ordering::Relaxed), speed: now.saturating_sub(last) as f64 * 4.0, state: "active", error: None });
                last = now;
            }
        })
    };
    let res = f(progress.clone()).await;
    ticker.abort();
    app.state::<Tasks>().0.lock().unwrap().remove(&id);
    match &res {
        Err(e) if e.to_string() == download::CANCELLED => { let _ = app.emit("dl-progress", ev(&progress, 0.0, "cancelled", Some(e.to_string()))); }
        Ok(_) => { let t = progress.total.load(Ordering::Relaxed); progress.done.store(t, Ordering::Relaxed); let _ = app.emit("dl-progress", ev(&progress, 0.0, "done", None)); }
        Err(e) => { let _ = app.emit("dl-progress", ev(&progress, 0.0, "error", Some(e.to_string()))); }
    }
    res
}

/// Kullanılacak Java'yı seçer: Ayarlar'daki yol (doluysa) -> Mojang'ın resmî çalışma zamanı (otomatik indirilir) -> uygun sistem Java'sı (yedek).
async fn resolve_java(app: &AppHandle, client: &reqwest::Client, root: &std::path::Path, custom: Option<&str>, component: &str, need: u32) -> Result<String> {
    if let Some(p) = custom.filter(|s| !s.trim().is_empty()) {
        return match launch::java_major(p).await {
            Some(h) if h >= need => Ok(p.to_string()),
            Some(h) => msg(format!("Ayarlar'daki Java {h} sürümü, bu Minecraft sürümü Java {need} ister. Java yolunu boş bırakırsan doğru Java otomatik indirilir.")),
            None => msg("Ayarlar'daki Java yolu çalışmıyor veya Java değil. Yolu boş bırakırsan Java otomatik indirilir."),
        };
    }
    for attempt in 0..2 {
        let (c, r, comp) = (client.clone(), root.to_path_buf(), component.to_string());
        let managed = run_task(app, format!("java-{component}"), format!("Java {need} çalışma zamanı"), |p| async move {
            runtime::ensure_runtime(&c, &r, &comp, runtime::ALL_JSON, &runtime::Trust::mojang(), &p).await
        }).await;
        match managed {
            Ok(path) => {
                let s = path.to_string_lossy().to_string();
                if launch::java_major(&s).await.is_some() { return Ok(s); }
                // Dosyalar var ama çalışmıyor: bozuk sayıp bir kez baştan doğrulayarak onar.
                runtime::invalidate(root, component);
                if attempt == 1 { return msg("İndirilen Java çalıştırılamadı. Antivirüs engelliyor olabilir; launcher'ın 'runtime' klasörünü silip tekrar dene."); }
            }
            Err(e) if e.to_string() == download::CANCELLED => return Err(e),
            Err(e) => {
                if let Some(h) = launch::java_major("java").await { if h >= need { return Ok("java".into()); } }
                return msg(format!("Java {need} indirilemedi ve bilgisayarda uygun Java bulunamadı. İnternet bağlantını kontrol edip tekrar dene. ({e})"));
            }
        }
    }
    msg("Java hazırlanamadı.")
}

#[tauri::command]
fn cancel_task(app: AppHandle, id: String) -> bool {
    match app.state::<Tasks>().0.lock().unwrap().get(&id) { Some(p) => { p.cancel(); true } None => false }
}

#[tauri::command]
fn list_runtimes(game_dir: Option<String>) -> Vec<runtime::RuntimeInfo> { runtime::list_runtimes(&root_dir(&game_dir)) }

#[tauri::command]
async fn install_version(app: AppHandle, http: State<'_, Http>, id: String, game_dir: Option<String>) -> Result<()> {
    let root = root_dir(&game_dir); let c = http.0.clone(); let vid = id.clone();
    run_task(&app, id.clone(), format!("Minecraft {id}"), |p| async move { install::install_version(&c, &root, &vid, install::ASSET_BASE, p).await }).await
}

/// Fabric/Quilt/Forge/NeoForge kurar; kurulan sürüm kimliğini döndürür.
#[tauri::command]
async fn install_loader(app: AppHandle, http: State<'_, Http>, kind: loaders::Kind, mc: String, java_path: Option<String>, game_dir: Option<String>) -> Result<String> {
    use loaders::Kind::*;
    let root = root_dir(&game_dir); let c = http.0.clone();
    let name = match kind { Fabric => "Fabric", Quilt => "Quilt", Forge => "Forge", NeoForge => "NeoForge" };
    let (mc2, app2) = (mc.clone(), app.clone());
    run_task(&app, format!("{name}-{mc}"), format!("{name} · Minecraft {mc}"), |p| async move {
        match kind {
            Fabric => loaders::install_profile_loader(&c, &root, loaders::FABRIC_META, &mc2, None, install::ASSET_BASE, p).await,
            Quilt => loaders::install_profile_loader(&c, &root, loaders::QUILT_META, &mc2, None, install::ASSET_BASE, p).await,
            Forge | NeoForge => {
                if !install::list_installed(&root).iter().any(|i| *i == mc2) { install::install_version(&c, &root, &mc2, install::ASSET_BASE, p.clone()).await?; }
                let (vanilla, _) = launch::load_version(&root, &mc2)?;
                let (component, need) = runtime::component_for(&vanilla);
                let java = resolve_java(&app2, &c, &root, java_path.as_deref(), &component, need).await?;
                let url = if kind == Forge { let v = loaders::forge_version(&c, loaders::FORGE_PROMOS, loaders::FORGE_META, &mc2).await?; loaders::forge_installer_url(&mc2, &v) }
                          else { let v = loaders::neoforge_version(&c, loaders::NEO_VERSIONS, &mc2).await?; loaders::neoforge_installer_url(&v) };
                loaders::run_installer(&c, &root, &url, &java).await
            }
        }
    }).await
}

#[tauri::command]
async fn mod_install(app: AppHandle, http: State<'_, Http>, profile_id: String, project_id: String, mc: String, loader: String, game_dir: Option<String>) -> Result<Vec<mods::LockEntry>> {
    let inst = mods::instance_dir(&root_dir(&game_dir), &profile_id)?; let c = http.0.clone(); let pid = project_id.clone();
    run_task(&app, format!("mod-{project_id}"), format!("Mod: {project_id}"), |p| async move { mods::install_mod(&c, &mods::Api::default(), &inst, &pid, &mc, &loader, &p).await }).await
}
#[derive(Serialize, Clone)]
struct DeviceEvent { user_code: String, verification_uri: String, expires_in: u64 }

/// Microsoft cihaz kodu girişi. Kod `auth-device-code` olayıyla arayüze gider; bu komut onay gelene kadar bekler.
#[tauri::command]
async fn ms_login(app: AppHandle, http: State<'_, Http>, authst: State<'_, auth::AuthState>, client_id: Option<String>, game_dir: Option<String>) -> Result<auth::AccountMeta> {
    let cid = auth::resolve_client_id(client_id.as_deref())?;
    let root = root_dir(&game_dir);
    auth::login_device(&http.0, &auth::Endpoints::default(), &cid, &root, &authst, |dc| {
        let _ = app.emit("auth-device-code", DeviceEvent { user_code: dc.user_code.clone(), verification_uri: dc.verification_uri.clone(), expires_in: dc.expires_in });
    }, std::time::Duration::from_secs(1)).await
}
#[tauri::command]
fn ms_login_cancel(authst: State<'_, auth::AuthState>) { authst.cancel_login() }
#[tauri::command]
fn list_accounts(game_dir: Option<String>) -> Vec<auth::AccountMeta> { auth::read_accounts(&root_dir(&game_dir)) }
#[tauri::command]
fn remove_account(authst: State<'_, auth::AuthState>, uuid: String, game_dir: Option<String>) -> Result<()> { auth::remove_account(&root_dir(&game_dir), &authst, &uuid) }
/// Azure uygulama kimliği kullanılabilir mi? (Ayarlardaki değer veya derleme sırasında verilen)
#[tauri::command]
fn auth_ready(client_id: Option<String>) -> Result<bool> { auth::resolve_client_id(client_id.as_deref()).map(|_| true) }

#[tauri::command]
async fn mod_search(http: State<'_, Http>, args: mods::SearchArgs) -> Result<serde_json::Value> { mods::search(&http.0, &mods::Api::default(), &args).await }

#[tauri::command]
async fn get_news(http: State<'_, Http>) -> Result<Vec<news::News>> { news::fetch_news(&http.0, news::NEWS_URL).await }

#[tauri::command]
fn mod_list(profile_id: String, game_dir: Option<String>) -> Result<Vec<mods::LockEntry>> { Ok(mods::read_lock(&mods::instance_dir(&root_dir(&game_dir), &profile_id)?)) }
#[tauri::command]
fn mod_remove(profile_id: String, project_id: String, game_dir: Option<String>) -> Result<()> { mods::remove_mod(&mods::instance_dir(&root_dir(&game_dir), &profile_id)?, &project_id) }
#[tauri::command]
async fn mod_check_updates(http: State<'_, Http>, profile_id: String, mc: String, loader: String, game_dir: Option<String>) -> Result<Vec<mods::UpdateInfo>> {
    mods::check_updates(&http.0, &mods::Api::default(), &mods::instance_dir(&root_dir(&game_dir), &profile_id)?, &mc, &loader).await
}

#[derive(Serialize)]
struct JavaInfo { found: bool, major: Option<u32> }

#[tauri::command]
async fn java_info(path: Option<String>) -> JavaInfo {
    let p = path.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "java".into());
    let major = launch::java_major(&p).await;
    JavaInfo { found: major.is_some(), major }
}

#[derive(Serialize, Clone)]
struct GameLog { line: String, level: &'static str }

#[tauri::command]
async fn launch_game(app: AppHandle, http: State<'_, Http>, authst: State<'_, auth::AuthState>, id: String, opts: launch::LaunchOpts) -> Result<u32> {
    let root = root_dir(&opts.game_dir);
    let mut opts = opts;
    if let Some(pid) = opts.instance.clone() { opts.game_dir = Some(mods::instance_dir(&root, &pid)?.to_string_lossy().to_string()); }
    // 1) Lisanslı hesap ŞART: önce hesabı çöz (gerekirse sessizce yenile). Hesap/lisans yoksa Java indirmeden önce durur.
    let Some(aid) = opts.account_id.clone() else { return msg("Oyunu başlatmak için önce Hesap sayfasından lisanslı Microsoft hesabınla giriş yap. Demo modu otomatik açılmaz.") };
    let cid = auth::resolve_client_id(opts.ms_client_id.as_deref())?;
    opts.account = Some(auth::session_for_launch(&http.0, &auth::Endpoints::default(), &cid, &root, &authst, &aid).await?);
    let (vj, jar_id) = launch::load_version(&root, &id)?;
    let (component, need) = runtime::component_for(&vj);
    let java = resolve_java(&app, &http.0, &root, opts.java_path.as_deref(), &component, need).await?;
    let natives = root.join("natives").join(format!("{}-{}", id, uuid::Uuid::new_v4()));
    launch::extract_natives(&root, &vj, &natives, &if opts.account.is_none() && opts.demo { ["is_demo_user"].into() } else { Default::default() })?;
    let cmd = launch::build_command(&root, &vj, &jar_id, &opts, &natives, java)?;
    std::fs::create_dir_all(&cmd.game_dir)?;
    let _ = app.emit("game-log", GameLog { line: format!("Başlatılıyor: {}", launch::redact(&cmd)), level: "i" });

    let mut c = tokio::process::Command::new(&cmd.java);
    c.args(&cmd.args).current_dir(&cmd.game_dir).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(false);
    launch::no_window(&mut c);
    let mut child = c.spawn()?;
    let pid = child.id().unwrap_or(0);
    for (stream, level) in [(child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), "i"), (child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), "w")] {
        if let Some(s) = stream {
            let app = app.clone();
            tokio::spawn(async move { launch::read_lossy_lines(s, |line| { let _ = app.emit("game-log", GameLog { line, level }); }).await; });
        }
    }
    let natives_dir = cmd.natives_dir.clone();
    tokio::spawn(async move {
        let status = child.wait().await;
        let _ = std::fs::remove_dir_all(natives_dir);
        let code = status.ok().and_then(|s| s.code());
        let _ = app.emit("game-exit", code);
    });
    Ok(pid)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let client = build_client();
    // Taşınabilir modda WebView2 verisi (ayarlar, profiller) de uygulamanın yanındaki data klasöründe kalır.
    if let Some(d) = exe_dir().filter(|d| d.join("portable.txt").exists()) { std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", d.join("data").join("webview")); }
    tauri::Builder::default()
        .setup(|_app| {
            #[cfg(target_os = "android")]
            { if let Ok(p) = _app.path().app_data_dir() { let _ = ANDROID_ROOT.set(p); } }
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Http(client))
        .manage(Tasks::default())
        .manage(auth::AuthState::new(auth::Vault::new(Box::new(auth::KeyringBackend))))
        .invoke_handler(tauri::generate_handler![system_info, get_manifest, list_installed, uninstall_version, install_version, java_info, launch_game, install_loader, mod_install, mod_list, mod_remove, mod_check_updates, cancel_task, list_runtimes, mod_search, get_news, ms_login, ms_login_cancel, list_accounts, remove_account, auth_ready])
        .run(tauri::generate_context!())
        .expect("uygulama başlatılamadı");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_mode_uses_data_folder_next_to_exe_only_when_marked() {
        let dir = std::env::temp_dir().join(format!("trl-port-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let default = PathBuf::from("/varsayilan");
        assert_eq!(data_root(Some(&dir), default.clone()), default, "işaret dosyası yoksa varsayılan klasör (mevcut kullanıcı verisi korunur)");
        std::fs::write(dir.join("portable.txt"), "x").unwrap();
        assert_eq!(data_root(Some(&dir), default.clone()), dir.join("data"));
        assert_eq!(data_root(None, default.clone()), default);
        assert!(!dir.join("data").exists(), "yalnızca yol hesaplanır; hiçbir klasör oluşturulmaz/silinmez");
    }

    #[test]
    fn user_agent_is_ascii_valid_and_names_the_repository() {
        assert!(USER_AGENT.is_ascii());
        assert!(USER_AGENT.starts_with("TurkiyeCraft-Launcher/0."));
        assert!(USER_AGENT.contains("(https://github.com/farukhansalic1-byte/TR-Launcher)"));
    }

    /// İstemci bu başlığı gerçekten ağa yazıyor mu?
    #[tokio::test]
    async fn client_sends_the_user_agent_header() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/x", l.local_addr().unwrap());
        let seen = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut b = [0u8; 4096]; let n = s.read(&mut b).await.unwrap();
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            String::from_utf8_lossy(&b[..n]).to_string()
        });
        build_client().get(url).send().await.unwrap();
        let req = seen.await.unwrap().to_lowercase();
        assert!(req.contains(&format!("user-agent: {}", USER_AGENT.to_lowercase())), "{req}");
    }

    /// Arayüzün (src/lib/tauri.ts) beklediği olay alanlarıyla birebir uyuşmalı.
    #[test]
    fn download_event_json_matches_frontend_contract() {
        let v = serde_json::to_value(DlEvent { id: "java-java-runtime-delta".into(), label: "Java 21 çalışma zamanı".into(), done: 1048576, total: 4194304, speed: 524288.0, state: "active", error: None }).unwrap();
        let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect(); keys.sort();
        assert_eq!(keys, ["done", "error", "id", "label", "speed", "state", "total"]);
        assert_eq!(v["state"], "active"); assert!(v["error"].is_null());
        for s in ["active", "done", "error", "cancelled"] { // arayüzdeki durum listesi
            assert_eq!(serde_json::to_value(DlEvent { id: "x".into(), label: "x".into(), done: 0, total: 0, speed: 0.0, state: s, error: None }).unwrap()["state"], s);
        }
    }
}
