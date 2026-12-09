//! Modrinth mod yönetimi: uyumlu sürümü bul, bağımlılıklarla indir, kilit dosyasında izle, kaldır, güncelle.
use crate::download::{fetch_file, Job, Progress};
use crate::error::{msg, Error, Result};
use crate::install::valid_id;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MODRINTH_API: &str = "https://api.modrinth.com/v2";
pub const MODRINTH_CDN: &str = "https://cdn.modrinth.com/";

#[derive(Debug, Clone, Deserialize)] pub struct MrHashes { pub sha1: String }
#[derive(Debug, Clone, Deserialize)] pub struct MrFile { pub url: String, pub filename: String, #[serde(default)] pub primary: bool, pub size: u64, pub hashes: MrHashes }
#[derive(Debug, Clone, Deserialize)] pub struct MrDep { pub project_id: Option<String>, pub version_id: Option<String>, pub dependency_type: String }
#[derive(Debug, Clone, Deserialize)]
pub struct MrVersion {
    pub id: String, pub project_id: String, pub version_number: String, pub files: Vec<MrFile>,
    #[serde(default)] pub dependencies: Vec<MrDep>,
    #[serde(default)] pub game_versions: Vec<String>,
    #[serde(default)] pub loaders: Vec<String>,
}
#[derive(Debug, Deserialize)] struct MrProject { title: String, slug: String }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LockEntry {
    pub project_id: String, pub slug: String, pub title: String,
    pub version_id: String, pub version_number: String, pub filename: String, pub sha1: String,
    pub source: String, pub dependency: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo { pub project_id: String, pub title: String, pub current: String, pub latest: String }

pub struct Api { pub base: String, pub cdn_prefix: String }
impl Default for Api { fn default() -> Self { Api { base: MODRINTH_API.into(), cdn_prefix: MODRINTH_CDN.into() } } }

pub fn mr_loaders(loader: &str) -> Result<Vec<&'static str>> {
    match loader {
        "Fabric" => Ok(vec!["fabric"]), "Quilt" => Ok(vec!["quilt", "fabric"]),
        "Forge" => Ok(vec!["forge"]), "NeoForge" => Ok(vec!["neoforge"]),
        _ => msg("Vanilla profiller mod desteklemez. Fabric, Quilt, Forge veya NeoForge profili seç."),
    }
}

fn valid_project(id: &str) -> bool { !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') }

/// Dosya adı yalnızca düz bir .jar adı olabilir (klasör geçişi yok).
pub fn safe_filename(n: &str) -> bool {
    n.ends_with(".jar") && !n.contains('/') && !n.contains('\\') && !n.contains("..") && !n.starts_with('.') && n.len() < 200
}

fn lock_path(instance: &Path) -> PathBuf { instance.join("trl-mods.json") }
pub fn read_lock(instance: &Path) -> Vec<LockEntry> {
    std::fs::read(lock_path(instance)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn write_lock(instance: &Path, l: &[LockEntry]) -> Result<()> {
    std::fs::create_dir_all(instance)?;
    let tmp = instance.join("trl-mods.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(l)?)?;
    std::fs::rename(tmp, lock_path(instance))?;
    Ok(())
}

async fn latest_compatible(client: &reqwest::Client, api: &Api, project: &str, mc: &str, loader: &str) -> Result<MrVersion> {
    if !valid_project(project) { return msg("Geçersiz proje kimliği."); }
    let loaders = serde_json::to_string(&mr_loaders(loader)?)?;
    let games = serde_json::to_string(&[mc])?;
    let list: Vec<MrVersion> = client.get(format!("{}/project/{project}/version", api.base))
        .query(&[("loaders", loaders), ("game_versions", games)]).send().await?.error_for_status()?.json().await?;
    list.into_iter().find(|v| v.files.iter().any(|f| f.primary) || !v.files.is_empty())
        .map_or_else(|| msg(format!("Bu mod {mc} ve {loader} için uyumlu sürüm yayımlamamış.")), Ok)
}

async fn project_info(client: &reqwest::Client, api: &Api, id: &str) -> Result<MrProject> {
    Ok(client.get(format!("{}/project/{id}", api.base)).send().await?.error_for_status()?.json().await?)
}

async fn version_by_id(client: &reqwest::Client, api: &Api, vid: &str) -> Result<MrVersion> {
    if !valid_project(vid) { return msg("Geçersiz sürüm kimliği."); }
    Ok(client.get(format!("{}/version/{vid}", api.base)).send().await?.error_for_status()?.json().await?)
}

fn compatible(v: &MrVersion, mc: &str, loaders: &[&str]) -> bool {
    v.game_versions.iter().any(|g| g == mc) && v.loaders.iter().any(|l| loaders.contains(&l.as_str()))
}

/// Bağımlılığı çözer. `version_id` verilmişse o sürüm (Minecraft sürümü ve yükleyiciyle uyumluysa) kullanılır;
/// uyumsuzsa ya da bulunamazsa projenin en yeni uyumlu sürümüne düşülür.
async fn resolve(client: &reqwest::Client, api: &Api, pid: Option<&str>, vid: Option<&str>, mc: &str, loader: &str) -> Result<MrVersion> {
    if let Some(vid) = vid {
        match version_by_id(client, api, vid).await {
            Ok(v) => {
                if compatible(&v, mc, &mr_loaders(loader)?) { return Ok(v); }
                return latest_compatible(client, api, &v.project_id, mc, loader).await;
            }
            Err(e) => { if pid.is_none() { return Err(e); } }
        }
    }
    match pid { Some(p) => latest_compatible(client, api, p, mc, loader).await, None => msg("Bağımlılığın proje veya sürüm kimliği yok.") }
}

pub async fn install_mod(client: &reqwest::Client, api: &Api, instance: &Path, project: &str, mc: &str, loader: &str, p: &Progress) -> Result<Vec<LockEntry>> {
    let mut installed = vec![];
    let mut visited: HashSet<String> = HashSet::new();
    // (proje kimliği, sürüm kimliği, bağımlılık mı, derinlik)
    let mut queue: Vec<(Option<String>, Option<String>, bool, u8)> = vec![(Some(project.to_string()), None, false, 0)];
    while let Some((pid, vid, is_dep, depth)) = queue.pop() {
        if vid.is_none() { if let Some(p) = &pid { if visited.contains(p) { continue; } } }
        let label = pid.clone().or(vid.clone()).unwrap_or_default();
        let v = resolve(client, api, pid.as_deref(), vid.as_deref(), mc, loader).await
            .map_err(|e| if is_dep { Error::Msg(format!("Gerekli bağımlılık ({label}) kurulamadı: {e}")) } else { e })?;
        if !visited.insert(v.project_id.clone()) { continue; }
        let file = v.files.iter().find(|f| f.primary).or(v.files.first()).cloned().ok_or_else(|| Error::Msg("Sürümde indirilebilir dosya yok.".into()))?;
        if !safe_filename(&file.filename) { return msg(format!("Güvensiz dosya adı reddedildi: {}", file.filename)); }
        if !file.url.starts_with(&api.cdn_prefix) { return msg("Dosya beklenen Modrinth CDN adresinde değil; indirme reddedildi."); }
        let mut lock = read_lock(instance);
        if let Some(cur) = lock.iter().find(|e| e.project_id == v.project_id) {
            if cur.version_id == v.id && instance.join("mods").join(&cur.filename).exists() { continue; }
        }
        let info = project_info(client, api, &v.project_id).await?;
        p.total.fetch_add(file.size, std::sync::atomic::Ordering::Relaxed);
        fetch_file(client, &Job { url: file.url.clone(), dest: instance.join("mods").join(&file.filename), sha1: Some(file.hashes.sha1.clone()), size: Some(file.size) }, p).await?;
        if let Some(old) = lock.iter().find(|e| e.project_id == v.project_id && e.filename != file.filename) { let _ = std::fs::remove_file(instance.join("mods").join(&old.filename)); }
        lock.retain(|e| e.project_id != v.project_id);
        let entry = LockEntry { project_id: v.project_id.clone(), slug: info.slug, title: info.title, version_id: v.id.clone(), version_number: v.version_number.clone(), filename: file.filename, sha1: file.hashes.sha1, source: "modrinth".into(), dependency: is_dep };
        lock.push(entry.clone());
        write_lock(instance, &lock)?;
        installed.push(entry);
        if depth < 4 {
            for d in v.dependencies.iter().filter(|d| d.dependency_type == "required") {
                if d.project_id.is_some() || d.version_id.is_some() { queue.push((d.project_id.clone(), d.version_id.clone(), true, depth + 1)); }
            }
        }
    }
    Ok(installed)
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchArgs { pub query: String, pub kind: String, pub loader: Option<String>, pub mc: Option<String>, pub category: Option<String>, pub sort: String, pub offset: u32 }

/// Modrinth araması (Rust tarafında: kimlikli User-Agent ve CORS/CSP bağımsızlığı için).
pub async fn search(client: &reqwest::Client, api: &Api, a: &SearchArgs) -> Result<serde_json::Value> {
    if !["mod", "resourcepack", "shader", "modpack"].contains(&a.kind.as_str()) { return msg("Geçersiz proje türü."); }
    if !["relevance", "downloads", "follows", "newest", "updated"].contains(&a.sort.as_str()) { return msg("Geçersiz sıralama."); }
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", a.kind)]];
    if a.kind == "mod" {
        if let Some(l) = a.loader.as_deref().filter(|l| !l.is_empty()) {
            facets.push(mr_loaders(l)?.iter().map(|x| format!("categories:{x}")).collect());
        }
    }
    if let Some(v) = a.mc.as_deref().filter(|v| !v.is_empty()) { if !valid_id(v) { return msg("Geçersiz Minecraft sürümü."); } facets.push(vec![format!("versions:{v}")]); }
    if let Some(c) = a.category.as_deref().filter(|c| !c.is_empty()) { if !valid_project(c) { return msg("Geçersiz kategori."); } facets.push(vec![format!("categories:{c}")]); }
    let resp = client.get(format!("{}/search", api.base))
        .query(&[("query", a.query.as_str()), ("facets", &serde_json::to_string(&facets)?), ("index", a.sort.as_str()), ("limit", "20"), ("offset", &a.offset.to_string())])
        .send().await?;
    match resp.status().as_u16() {
        200 => Ok(resp.json().await?),
        429 => msg("Modrinth istek sınırına ulaşıldı. Biraz bekleyip tekrar dene."),
        c => msg(format!("Modrinth araması başarısız oldu (HTTP {c}).")),
    }
}

pub fn remove_mod(instance: &Path, project: &str) -> Result<()> {
    let mut lock = read_lock(instance);
    let Some(e) = lock.iter().find(|e| e.project_id == project).cloned() else { return msg("Bu mod bu profilde kayıtlı değil.") };
    if !safe_filename(&e.filename) { return msg("Kayıtlı dosya adı güvensiz."); }
    let f = instance.join("mods").join(&e.filename);
    if f.exists() { std::fs::remove_file(f)?; }
    lock.retain(|x| x.project_id != project);
    write_lock(instance, &lock)
}

pub async fn check_updates(client: &reqwest::Client, api: &Api, instance: &Path, mc: &str, loader: &str) -> Result<Vec<UpdateInfo>> {
    let mut out = vec![];
    for e in read_lock(instance) {
        if let Ok(v) = latest_compatible(client, api, &e.project_id, mc, loader).await {
            if v.id != e.version_id { out.push(UpdateInfo { project_id: e.project_id, title: e.title, current: e.version_number, latest: v.version_number }); }
        }
    }
    Ok(out)
}

pub fn instance_dir(root: &Path, profile_id: &str) -> Result<PathBuf> {
    if !valid_id(profile_id) { return msg("Geçersiz profil kimliği."); }
    Ok(root.join("instances").join(profile_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    fn sha(b: &[u8]) -> String { use sha1::{Digest, Sha1}; hex::encode(Sha1::digest(b)) }

    /// Yol (sorgu hariç) -> gövde; gelen tam istek yollarını kaydeder.
    async fn serve(routes: HashMap<String, Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(Mutex::new(vec![])); let log2 = log.clone();
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap(); let routes = routes.clone(); let log = log2.clone();
            tokio::spawn(async move {
                let mut b = [0u8; 4096]; let n = s.read(&mut b).await.unwrap_or(0);
                let full = String::from_utf8_lossy(&b[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(full.clone());
                let path = full.split('?').next().unwrap().to_string();
                let (code, body) = match routes.get(&path) { Some(x) => ("200 OK", x.clone()), None => ("404 Not Found", vec![]) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }});
        (base, log)
    }
    fn tmp() -> PathBuf { std::env::temp_dir().join(format!("trl-mod-{}", uuid::Uuid::new_v4())) }

    fn version(id: &str, pid: &str, num: &str, file: &str, content: &[u8], cdn: &str, deps: &str) -> String {
        format!(r#"[{{"id":"{id}","project_id":"{pid}","version_number":"{num}","files":[{{"url":"{cdn}/{file}","filename":"{file}","primary":true,"size":{},"hashes":{{"sha1":"{}"}}}}],"dependencies":{deps}}}]"#, content.len(), sha(content))
    }

    async fn setup() -> (String, Arc<Mutex<Vec<String>>>, Api) {
        // iki aşamalı: adresi öğrenmek için önce boş sunucu aç, sonra gerçek rotalarla yeniden aç
        let probe = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let addr = probe.local_addr().unwrap(); drop(probe);
        let base = format!("http://{addr}");
        let cdn = format!("{base}/cdn");
        let (a, b) = (b"mod-a-bytes".to_vec(), b"mod-b-bytes".to_vec());
        let mut r: HashMap<String, Vec<u8>> = HashMap::new();
        r.insert("/api/project/AAAA/version".into(), version("va1", "AAAA", "1.0", "a-1.0.jar", &a, &cdn, r#"[{"project_id":"BBBB","version_id":null,"dependency_type":"required"},{"project_id":"OPTO","version_id":null,"dependency_type":"optional"}]"#).into_bytes());
        r.insert("/api/project/BBBB/version".into(), version("vb1", "BBBB", "2.0", "b-2.0.jar", &b, &cdn, "[]").into_bytes());
        r.insert("/api/project/AAAA".into(), br#"{"title":"Mod A","slug":"mod-a"}"#.to_vec());
        r.insert("/api/project/BBBB".into(), br#"{"title":"Lib B","slug":"lib-b"}"#.to_vec());
        r.insert("/cdn/a-1.0.jar".into(), a); r.insert("/cdn/b-2.0.jar".into(), b);
        let l = tokio::net::TcpListener::bind(addr).await.unwrap();
        let log = Arc::new(Mutex::new(vec![])); let log2 = log.clone();
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap(); let routes = r.clone(); let log = log2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096]; let n = s.read(&mut buf).await.unwrap_or(0);
                let full = String::from_utf8_lossy(&buf[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(full.clone());
                let (code, body) = match routes.get(full.split('?').next().unwrap()) { Some(x) => ("200 OK", x.clone()), None => ("404 Not Found", vec![]) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }});
        (base.clone(), log, Api { base: format!("{base}/api"), cdn_prefix: format!("{base}/cdn/") })
    }

    /// Önce dinleyiciyi aç, adresi öğren, rotaları o adresle kur.
    async fn start(build: impl FnOnce(&str) -> HashMap<String, Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let routes = build(&base);
        let log = Arc::new(Mutex::new(vec![])); let log2 = log.clone();
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap(); let routes = routes.clone(); let log = log2.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096]; let n = s.read(&mut buf).await.unwrap_or(0);
                let full = String::from_utf8_lossy(&buf[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(full.clone());
                let (code, body) = match routes.get(full.split('?').next().unwrap()) { Some(x) => ("200 OK", x.clone()), None => ("404 Not Found", vec![]) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }});
        (base, log)
    }
    fn ver_json(id: &str, pid: &str, num: &str, file: &str, content: &[u8], cdn: &str, deps: &str, games: &str, loaders: &str) -> String {
        format!(r#"{{"id":"{id}","project_id":"{pid}","version_number":"{num}","game_versions":{games},"loaders":{loaders},"files":[{{"url":"{cdn}/{file}","filename":"{file}","primary":true,"size":{},"hashes":{{"sha1":"{}"}}}}],"dependencies":{deps}}}"#, content.len(), sha(content))
    }

    /// AAAA, yalnızca `version_id` ile BBBB'nin belirli bir sürümüne (1.5) bağlı.
    fn dep_routes(base: &str, pinned_games: &str, with_version_endpoint: bool) -> HashMap<String, Vec<u8>> {
        let (a, b15, b20) = (b"mod-a".to_vec(), b"lib-b-1.5".to_vec(), b"lib-b-2.0".to_vec());
        let cdn = format!("{base}/cdn");
        let mut r: HashMap<String, Vec<u8>> = HashMap::new();
        r.insert("/api/project/AAAA/version".into(), format!("[{}]", ver_json("va1", "AAAA", "1.0", "a-1.0.jar", &a, &cdn, r#"[{"project_id":null,"version_id":"VB15","dependency_type":"required"}]"#, r#"["1.21.1"]"#, r#"["fabric"]"#)).into_bytes());
        r.insert("/api/project/BBBB/version".into(), format!("[{}]", ver_json("vb20", "BBBB", "2.0", "b-2.0.jar", &b20, &cdn, "[]", r#"["1.21.1"]"#, r#"["fabric"]"#)).into_bytes());
        if with_version_endpoint { r.insert("/api/version/VB15".into(), ver_json("VB15", "BBBB", "1.5", "b-1.5.jar", &b15, &cdn, "[]", pinned_games, r#"["fabric"]"#).into_bytes()); }
        r.insert("/api/project/AAAA".into(), br#"{"title":"Mod A","slug":"mod-a"}"#.to_vec());
        r.insert("/api/project/BBBB".into(), br#"{"title":"Lib B","slug":"lib-b"}"#.to_vec());
        r.insert("/cdn/a-1.0.jar".into(), a); r.insert("/cdn/b-1.5.jar".into(), b15); r.insert("/cdn/b-2.0.jar".into(), b20);
        r
    }
    fn api_for(base: &str) -> Api { Api { base: format!("{base}/api"), cdn_prefix: format!("{base}/cdn/") } }

    #[tokio::test]
    async fn dependency_given_only_by_version_id_is_installed_pinned_when_compatible() {
        let (base, _l) = start(|b| dep_routes(b, r#"["1.21.1"]"#, true)).await; let inst = tmp();
        let done = install_mod(&reqwest::Client::new(), &api_for(&base), &inst, "AAAA", "1.21.1", "Fabric", &Progress::default()).await.unwrap();
        assert_eq!(done.len(), 2);
        assert!(inst.join("mods/b-1.5.jar").exists() && !inst.join("mods/b-2.0.jar").exists(), "sabitlenmiş sürüm seçilmeli");
        let lock = read_lock(&inst); let b = lock.iter().find(|e| e.project_id == "BBBB").unwrap();
        assert!(b.dependency && b.version_number == "1.5");
    }

    #[tokio::test]
    async fn pinned_dependency_incompatible_with_minecraft_version_falls_back_to_latest_compatible() {
        let (base, _l) = start(|b| dep_routes(b, r#"["1.20"]"#, true)).await; let inst = tmp();
        install_mod(&reqwest::Client::new(), &api_for(&base), &inst, "AAAA", "1.21.1", "Fabric", &Progress::default()).await.unwrap();
        assert!(inst.join("mods/b-2.0.jar").exists() && !inst.join("mods/b-1.5.jar").exists());
    }

    #[tokio::test]
    async fn unresolvable_version_only_dependency_is_a_clear_error() {
        let (base, _l) = start(|b| dep_routes(b, r#"["1.21.1"]"#, false)).await; // /version/VB15 yok (404)
        let e = install_mod(&reqwest::Client::new(), &api_for(&base), &tmp(), "AAAA", "1.21.1", "Fabric", &Progress::default()).await.unwrap_err();
        assert!(e.to_string().contains("Gerekli bağımlılık"), "{e}");
    }

    #[tokio::test]
    async fn search_builds_facets_with_loader_version_and_category_and_validates_input() {
        let (base, log) = start(|_| { let mut r = HashMap::new(); r.insert("/api/search".to_string(), br#"{"hits":[],"total_hits":0}"#.to_vec()); r }).await;
        let api = api_for(&base); let c = reqwest::Client::new();
        let args = SearchArgs { query: "sodium".into(), kind: "mod".into(), loader: Some("Quilt".into()), mc: Some("1.21.1".into()), category: Some("optimization".into()), sort: "downloads".into(), offset: 20 };
        let v = search(&c, &api, &args).await.unwrap();
        assert_eq!(v["total_hits"], 0);
        let q = log.lock().unwrap().iter().find(|p| p.starts_with("/api/search")).cloned().unwrap();
        let dec = q.replace("%22", "\"").replace("%5B", "[").replace("%5D", "]").replace("%3A", ":").replace("%2C", ",");
        assert!(dec.contains(r#"["project_type:mod"]"#) && dec.contains(r#"["categories:quilt","categories:fabric"]"#) && dec.contains(r#"["versions:1.21.1"]"#) && dec.contains(r#"["categories:optimization"]"#), "{dec}");
        assert!(q.contains("index=downloads") && q.contains("offset=20") && q.contains("query=sodium"));
        for bad in [SearchArgs { kind: "evil".into(), ..args.clone() }, SearchArgs { sort: "x;drop".into(), ..args.clone() }, SearchArgs { mc: Some("../x".into()), ..args.clone() }, SearchArgs { category: Some("a b".into()), ..args.clone() }] {
            assert!(search(&c, &api, &bad).await.is_err());
        }
        // sunucu hatası anlaşılır Türkçe mesaja çevrilir
        let dead = Api { base: format!("{base}/yok"), cdn_prefix: String::new() };
        assert!(search(&c, &dead, &args).await.unwrap_err().to_string().contains("HTTP 404"));
    }

    #[test]
    fn filename_and_loader_rules() {
        assert!(safe_filename("sodium-1.0.jar")); assert!(!safe_filename("../x.jar")); assert!(!safe_filename("a/b.jar")); assert!(!safe_filename("x.exe"));
        assert_eq!(mr_loaders("Quilt").unwrap(), vec!["quilt", "fabric"]);
        assert!(mr_loaders("Vanilla").is_err());
    }

    #[tokio::test]
    async fn installs_mod_with_required_dependency_only_and_filters_by_version_and_loader() {
        let (_b, log, api) = setup().await;
        let inst = tmp();
        let installed = install_mod(&reqwest::Client::new(), &api, &inst, "AAAA", "1.21.1", "Fabric", &Progress::default()).await.unwrap();
        assert_eq!(installed.len(), 2);
        assert!(inst.join("mods/a-1.0.jar").exists() && inst.join("mods/b-2.0.jar").exists(), "bağımlılık dahil indirilmeli");
        let lock = read_lock(&inst);
        assert!(lock.iter().find(|e| e.project_id == "BBBB").unwrap().dependency);
        assert!(!log.lock().unwrap().iter().any(|p| p.contains("OPTO")), "isteğe bağlı bağımlılık indirilmemeli");
        let q = log.lock().unwrap().iter().find(|p| p.starts_with("/api/project/AAAA/version")).cloned().unwrap();
        assert!(q.contains("game_versions=%5B%221.21.1%22%5D") && q.contains("loaders=%5B%22fabric%22%5D"), "uyumluluk filtresi isteğe girmeli: {q}");
    }

    #[tokio::test]
    async fn reinstall_is_idempotent_then_remove_cleans_file_and_lock() {
        let (_b, log, api) = setup().await;
        let inst = tmp(); let c = reqwest::Client::new();
        install_mod(&c, &api, &inst, "BBBB", "1.21.1", "Fabric", &Progress::default()).await.unwrap();
        let before = log.lock().unwrap().len();
        let again = install_mod(&c, &api, &inst, "BBBB", "1.21.1", "Fabric", &Progress::default()).await.unwrap();
        assert!(again.is_empty(), "aynı sürüm tekrar indirilmemeli");
        assert!(!log.lock().unwrap()[before..].iter().any(|p| p.contains("/cdn/")));
        remove_mod(&inst, "BBBB").unwrap();
        assert!(!inst.join("mods/b-2.0.jar").exists());
        assert!(read_lock(&inst).is_empty());
        assert!(remove_mod(&inst, "BBBB").is_err());
    }

    #[tokio::test]
    async fn vanilla_profile_rejected_and_foreign_cdn_rejected() {
        let (base, _l, api) = setup().await; let c = reqwest::Client::new();
        assert!(install_mod(&c, &api, &tmp(), "AAAA", "1.21.1", "Vanilla", &Progress::default()).await.is_err());
        let evil = Api { base: api.base.clone(), cdn_prefix: "https://cdn.modrinth.com/".into() };
        let e = install_mod(&c, &evil, &tmp(), "BBBB", "1.21.1", "Fabric", &Progress::default()).await.unwrap_err();
        assert!(e.to_string().contains("CDN"), "{e}"); let _ = base;
    }

    #[tokio::test]
    async fn detects_available_update() {
        let (_b, _l, api) = setup().await;
        let inst = tmp();
        write_lock(&inst, &[LockEntry { project_id: "BBBB".into(), slug: "lib-b".into(), title: "Lib B".into(), version_id: "old".into(), version_number: "1.0".into(), filename: "b-1.0.jar".into(), sha1: "x".into(), source: "modrinth".into(), dependency: false }]).unwrap();
        let u = check_updates(&reqwest::Client::new(), &api, &inst, "1.21.1", "Fabric").await.unwrap();
        assert_eq!(u.len(), 1); assert_eq!(u[0].latest, "2.0");
    }
}
