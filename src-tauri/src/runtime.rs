//! Mojang'ın resmî Java çalışma zamanı (JRE) sistemi: metadata -> sürüm seçimi -> güvenli indirme -> doğrulama.
use crate::download::{fetch_all, Job, Progress};
use crate::error::{msg, Result};
use crate::install::{safe_rel, valid_id};
use crate::mojang::VersionJson;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

pub const ALL_JSON: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const TRUSTED_HOSTS: [&str; 5] = ["launchermeta.mojang.com", "piston-meta.mojang.com", "piston-data.mojang.com", "libraries.minecraft.net", "resources.download.minecraft.net"];
const MAX_MANIFEST: u64 = 8 * 1024 * 1024;
const MARKER: &str = ".trl-runtime.json";
const MANIFEST_COPY: &str = ".trl-manifest.json";

/// Yalnızca Mojang'a ait HTTPS adreslerini kabul eder.
pub struct Trust { hosts: Vec<String>, local_http: bool }
impl Trust {
    pub fn mojang() -> Self { Trust { hosts: TRUSTED_HOSTS.iter().map(|s| s.to_string()).collect(), local_http: false } }
    #[cfg(test)] pub fn local() -> Self { Trust { hosts: vec![], local_http: true } }
    pub fn check(&self, url: &str) -> Result<()> {
        if self.local_http && url.starts_with("http://127.0.0.1:") { return Ok(()); }
        let Some(rest) = url.strip_prefix("https://") else { return msg(format!("Güvenli olmayan indirme adresi reddedildi: {url}")) };
        let host = rest.split('/').next().unwrap_or("");
        if host.contains('@') || host.contains(':') || !self.hosts.iter().any(|h| h == host) {
            return msg(format!("Güvenilmeyen indirme adresi reddedildi: {url}"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)] pub struct RtManifestRef { pub sha1: String, pub size: u64, pub url: String }
#[derive(Debug, Clone, Deserialize)] pub struct RtVersion { pub name: String }
#[derive(Debug, Clone, Deserialize)] pub struct RtEntry { pub manifest: RtManifestRef, pub version: RtVersion }
type AllRuntimes = HashMap<String, HashMap<String, Vec<RtEntry>>>;
#[derive(Debug, Clone, Deserialize)] struct RawDl { sha1: String, size: u64, url: String }
#[derive(Debug, Clone, Deserialize)] struct Dls { raw: Option<RawDl> }
#[derive(Debug, Clone, Deserialize)] struct FileEntry { #[serde(rename = "type")] kind: String, downloads: Option<Dls>, executable: Option<bool>, target: Option<String> }
#[derive(Debug, Deserialize)] struct RtFiles { files: HashMap<String, FileEntry> }
#[derive(Debug, Serialize, Deserialize)] struct Marker { component: String, version: String, manifest_sha1: String }

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeInfo { pub component: String, pub version: String, pub major: Option<u32> }

pub fn platform_key() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) { Some("windows-x64") }
    else if cfg!(all(target_os = "windows", target_arch = "x86")) { Some("windows-x86") }
    else if cfg!(all(target_os = "windows", target_arch = "aarch64")) { Some("windows-arm64") }
    else if cfg!(all(target_os = "linux", target_arch = "x86_64")) { Some("linux") }
    else if cfg!(all(target_os = "linux", target_arch = "x86")) { Some("linux-i386") }
    else if cfg!(all(target_os = "macos", target_arch = "aarch64")) { Some("mac-os-arm64") }
    else if cfg!(all(target_os = "macos", target_arch = "x86_64")) { Some("mac-os") }
    else { None }
}

/// Sürüm JSON'undan gereken çalışma zamanı: (bileşen, Java ana sürümü). `javaVersion` yoksa (1.16 ve öncesi) Java 8.
pub fn component_for(vj: &VersionJson) -> (String, u32) {
    match &vj.java_version { Some(j) => (j.component.clone(), j.major), None => ("jre-legacy".into(), 8) }
}

/// Bilinen Mojang bileşen adlarının Java ana sürümü (yalnızca gösterim için; seçim her zaman sürüm JSON'undan yapılır).
pub fn component_major(c: &str) -> Option<u32> {
    match c { "jre-legacy" => Some(8), "java-runtime-alpha" => Some(16), "java-runtime-beta" | "java-runtime-gamma" | "java-runtime-gamma-snapshot" => Some(17), "java-runtime-delta" => Some(21), "java-runtime-epsilon" => Some(25), _ => None }
}

pub fn runtime_dir(root: &Path, component: &str) -> PathBuf { root.join("runtime").join(component) }

pub fn java_exe(dir: &Path) -> PathBuf {
    if cfg!(windows) { dir.join("bin").join("java.exe") }
    else if cfg!(target_os = "macos") { dir.join("jre.bundle/Contents/Home/bin/java") }
    else { dir.join("bin").join("java") }
}

fn read_manifest_copy(dir: &Path) -> Option<RtFiles> { serde_json::from_slice(&std::fs::read(dir.join(MANIFEST_COPY)).ok()?).ok() }
fn read_marker(dir: &Path) -> Option<Marker> { serde_json::from_slice(&std::fs::read(dir.join(MARKER)).ok()?).ok() }

/// Çevrimdışı hızlı denetim: işaretçi + manifest kopyası var, her dosya mevcut ve boyutu doğru.
pub fn quick_verify(dir: &Path) -> bool {
    if read_marker(dir).is_none() { return false; }
    let Some(m) = read_manifest_copy(dir) else { return false };
    if !java_exe(dir).exists() { return false; }
    m.files.iter().all(|(path, fe)| {
        if fe.kind != "file" { return true; }
        let Some(raw) = fe.downloads.as_ref().and_then(|d| d.raw.as_ref()) else { return false };
        safe_rel(path).ok().and_then(|r| std::fs::metadata(dir.join(r)).ok()).map_or(false, |md| md.len() == raw.size)
    })
}

/// Kurulumu güvenilmez saymak için işaretçiyi siler; sonraki `ensure_runtime` tüm dosyaları baştan doğrular.
pub fn invalidate(root: &Path, component: &str) { if valid_id(component) { let _ = std::fs::remove_file(runtime_dir(root, component).join(MARKER)); } }

pub fn list_runtimes(root: &Path) -> Vec<RuntimeInfo> {
    let Ok(rd) = std::fs::read_dir(root.join("runtime")) else { return vec![] };
    let mut v: Vec<RuntimeInfo> = rd.flatten().filter_map(|e| {
        let c = e.file_name().to_string_lossy().to_string();
        let m = read_marker(&e.path())?;
        quick_verify(&e.path()).then(|| RuntimeInfo { major: component_major(&c), component: c, version: m.version })
    }).collect();
    v.sort_by(|a, b| a.component.cmp(&b.component));
    v
}

fn sha1_hex(b: &[u8]) -> String { hex::encode(Sha1::digest(b)) }

async fn fetch_metadata(client: &reqwest::Client, all_url: &str, trust: &Trust, component: &str, plat: &str) -> Result<RtEntry> {
    trust.check(all_url)?;
    let bytes = client.get(all_url).send().await?.error_for_status()?.bytes().await?;
    let all: AllRuntimes = serde_json::from_slice(&bytes).map_err(|_| crate::error::Error::Msg("Mojang Java metadata dosyası bozuk veya beklenen biçimde değil.".into()))?;
    all.get(plat).and_then(|m| m.get(component)).and_then(|v| v.first()).cloned()
        .map_or_else(|| msg(format!("Mojang bu işletim sistemi ({plat}) için '{component}' Java çalışma zamanını sunmuyor.")), Ok)
}

/// Gerekli Java çalışma zamanının kurulu ve sağlam olmasını sağlar; yoksa indirir. `java` çalıştırılabilir yolunu döndürür.
/// İnternet yoksa ve yerel kurulum sağlamsa yerel kurulum kullanılır.
pub async fn ensure_runtime(client: &reqwest::Client, root: &Path, component: &str, all_url: &str, trust: &Trust, p: &Progress) -> Result<PathBuf> {
    if !valid_id(component) { return msg("Geçersiz Java çalışma zamanı adı."); }
    let Some(plat) = platform_key() else { return msg("Bu işletim sistemi için Mojang Java çalışma zamanı sunmuyor.") };
    let dir = runtime_dir(root, component);
    let local_ok = quick_verify(&dir);

    let entry = match fetch_metadata(client, all_url, trust, component, plat).await {
        Ok(e) => e,
        Err(e) => return if local_ok { Ok(java_exe(&dir)) } else { Err(e) },
    };
    if local_ok && read_marker(&dir).map_or(false, |m| m.manifest_sha1 == entry.manifest.sha1) { return Ok(java_exe(&dir)); }

    // Tam eşitleme. İşaretçi silinir: yarım kalan kurulum "sağlam" sayılmaz; sonraki çalıştırmada geçerli dosyalar atlanarak devam edilir.
    let _ = std::fs::remove_file(dir.join(MARKER));
    trust.check(&entry.manifest.url)?;
    if entry.manifest.size > MAX_MANIFEST { return msg("Java manifesti beklenenden büyük; reddedildi."); }
    let mbytes = client.get(&entry.manifest.url).send().await?.error_for_status()?.bytes().await?;
    if mbytes.len() as u64 != entry.manifest.size || !sha1_hex(&mbytes).eq_ignore_ascii_case(&entry.manifest.sha1) {
        return msg("Java manifesti doğrulanamadı (boyut/SHA1 uyuşmuyor); indirme durduruldu.");
    }
    let files: RtFiles = serde_json::from_slice(&mbytes).map_err(|_| crate::error::Error::Msg("Java manifesti bozuk.".into()))?;

    let mut jobs = vec![]; let mut links = vec![]; let mut exec = vec![];
    for (path, fe) in &files.files {
        let rel = safe_rel(path)?;
        match fe.kind.as_str() {
            "directory" => tokio::fs::create_dir_all(dir.join(&rel)).await?,
            "file" => {
                let Some(raw) = fe.downloads.as_ref().and_then(|d| d.raw.as_ref()) else { return msg(format!("Java manifestinde '{path}' için indirme bilgisi yok.")) };
                trust.check(&raw.url)?;
                if fe.executable == Some(true) { exec.push(dir.join(&rel)); }
                jobs.push(Job { url: raw.url.clone(), dest: dir.join(&rel), sha1: Some(raw.sha1.clone()), size: Some(raw.size) });
            }
            "link" => links.push((rel, fe.target.clone().unwrap_or_default())),
            other => return msg(format!("Bilinmeyen Java dosya türü: {other}")),
        }
    }
    p.total.store(jobs.iter().map(|j| j.size.unwrap_or(0)).sum(), Ordering::Relaxed);
    p.done.store(0, Ordering::Relaxed);
    fetch_all(client, jobs, 8, p).await?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for f in &exec { if let Ok(m) = std::fs::metadata(f) { let mut perm = m.permissions(); perm.set_mode(perm.mode() | 0o755); let _ = std::fs::set_permissions(f, perm); } }
        for (rel, target) in &links {
            if target.is_empty() || Path::new(target).is_absolute() || target.contains("..") { return msg("Java manifestinde güvensiz sembolik bağlantı reddedildi."); }
            let at = dir.join(rel);
            if let Some(d) = at.parent() { std::fs::create_dir_all(d)?; }
            let _ = std::fs::remove_file(&at);
            std::os::unix::fs::symlink(target, at)?;
        }
    }
    #[cfg(not(unix))] { let _ = (&exec, &links); }

    if !java_exe(&dir).exists() { return msg("Java çalışma zamanı eksik: java çalıştırılabilir dosyası bulunamadı."); }
    tokio::fs::write(dir.join(MANIFEST_COPY), &mbytes).await?;
    tokio::fs::write(dir.join(MARKER), serde_json::to_vec(&Marker { component: component.into(), version: entry.version.name, manifest_sha1: entry.manifest.sha1 })?).await?;
    Ok(java_exe(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const COMP: &str = "java-runtime-delta";
    fn tmp() -> PathBuf { std::env::temp_dir().join(format!("trl-rt-{}", uuid::Uuid::new_v4())) }
    fn sha(b: &[u8]) -> String { sha1_hex(b) }

    struct Fx { all_url: String, base: String, log: Arc<Mutex<Vec<String>>> }

    /// `files`: (yol, içerik, çalıştırılabilir). Her test mutate ile metadata'yı bozabilir.
    async fn fixture(files: &[(&str, &[u8], bool)], mutate: impl FnOnce(&mut HashMap<String, Vec<u8>>, &str)) -> Fx {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let mut entries = vec![r#""bin":{"type":"directory"},"lib":{"type":"directory"}"#.to_string()];
        let mut routes: HashMap<String, Vec<u8>> = HashMap::new();
        for (path, content, ex) in files {
            entries.push(format!(r#""{path}":{{"type":"file","executable":{ex},"downloads":{{"raw":{{"sha1":"{}","size":{},"url":"{base}/f/{path}"}}}}}}"#, sha(content), content.len()));
            routes.insert(format!("/f/{path}"), content.to_vec());
        }
        let manifest = format!(r#"{{"files":{{{}}}}}"#, entries.join(",")).into_bytes();
        let all = format!(r#"{{"{plat}":{{"{COMP}":[{{"manifest":{{"sha1":"{}","size":{},"url":"{base}/manifest.json"}},"version":{{"name":"21.0.7"}}}}]}}}}"#, sha(&manifest), manifest.len(), plat = platform_key().unwrap()).into_bytes();
        routes.insert("/manifest.json".into(), manifest); routes.insert("/all.json".into(), all);
        mutate(&mut routes, &base);
        let log = Arc::new(Mutex::new(vec![])); let log2 = log.clone();
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap(); let routes = routes.clone(); let log = log2.clone();
            tokio::spawn(async move {
                let mut b = [0u8; 4096]; let n = s.read(&mut b).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&b[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(path.clone());
                let (code, body) = match routes.get(&path) { Some(x) => ("200 OK", x.clone()), None => ("404 Not Found", vec![]) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }});
        Fx { all_url: format!("{base}/all.json"), base, log }
    }
    const FILES: [(&str, &[u8], bool); 4] = [("bin/java", b"#!/bin/sh\n", true), ("bin/java.exe", b"MZ-fake-exe", true), ("jre.bundle/Contents/Home/bin/java", b"#!/bin/sh\n", true), ("lib/modules", b"modules-data-123", false)];
    async fn run(fx: &Fx, root: &Path, p: &Progress) -> Result<PathBuf> { ensure_runtime(&reqwest::Client::new(), root, COMP, &fx.all_url, &Trust::local(), p).await }
    fn dl_count(fx: &Fx) -> usize { fx.log.lock().unwrap().iter().filter(|p| p.starts_with("/f/")).count() }

    #[test]
    fn selects_component_from_version_json() {
        let with: VersionJson = serde_json::from_str(r#"{"id":"1.21.1","mainClass":"m","javaVersion":{"component":"java-runtime-delta","majorVersion":21}}"#).unwrap();
        let g: VersionJson = serde_json::from_str(r#"{"id":"1.18","mainClass":"m","javaVersion":{"component":"java-runtime-gamma","majorVersion":17}}"#).unwrap();
        let old: VersionJson = serde_json::from_str(r#"{"id":"1.12.2","mainClass":"m"}"#).unwrap();
        assert_eq!(component_for(&with), ("java-runtime-delta".to_string(), 21));
        assert_eq!(component_for(&g), ("java-runtime-gamma".to_string(), 17));
        assert_eq!(component_for(&old), ("jre-legacy".to_string(), 8));
        // yükleyici sürümü ebeveynin javaVersion'ını devralır
        let child: VersionJson = serde_json::from_str(r#"{"id":"fabric-x","inheritsFrom":"1.21.1","mainClass":"k"}"#).unwrap();
        assert_eq!(component_for(&crate::mojang::merge(&with, &child)).1, 21);
        assert_eq!(component_major("jre-legacy"), Some(8)); assert_eq!(component_major("java-runtime-epsilon"), Some(25)); assert_eq!(component_major("yeni-bilesen"), None);
    }

    #[test]
    fn trust_accepts_only_mojang_https() {
        let t = Trust::mojang();
        assert!(t.check("https://piston-data.mojang.com/v1/objects/ab/x").is_ok());
        assert!(t.check("https://launchermeta.mojang.com/v1/products/x/all.json").is_ok());
        for bad in ["http://piston-data.mojang.com/x", "https://evil.example/x", "https://piston-data.mojang.com.evil.example/x", "https://piston-data.mojang.com@evil.example/x", "https://piston-data.mojang.com:444/x", "ftp://x", ""] {
            assert!(t.check(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn installs_verifies_and_does_not_redownload() {
        let fx = fixture(&FILES, |_, _| {}).await; let root = tmp(); let p = Progress::default();
        let java = run(&fx, &root, &p).await.unwrap();
        assert!(java.exists(), "{java:?}");
        assert_eq!(std::fs::read(runtime_dir(&root, COMP).join("lib/modules")).unwrap(), b"modules-data-123");
        assert_eq!(p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
        let first = dl_count(&fx); assert!(first >= 3);
        run(&fx, &root, &Progress::default()).await.unwrap();
        assert_eq!(dl_count(&fx), first, "aynı sürüm tekrar indirilmemeli");
        let l = list_runtimes(&root); assert_eq!(l.len(), 1); assert_eq!(l[0].version, "21.0.7"); assert_eq!(l[0].major, Some(21));
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; assert!(std::fs::metadata(&java).unwrap().permissions().mode() & 0o100 != 0); }
    }

    #[tokio::test]
    async fn offline_uses_healthy_local_runtime_but_fails_without_one() {
        let fx = fixture(&FILES, |_, _| {}).await; let root = tmp();
        let java = run(&fx, &root, &Progress::default()).await.unwrap();
        let dead = Fx { all_url: "http://127.0.0.1:9/all.json".into(), base: String::new(), log: Arc::new(Mutex::new(vec![])) };
        assert_eq!(run(&dead, &root, &Progress::default()).await.unwrap(), java, "çevrimdışı yerel kurulum kullanılmalı");
        assert!(run(&dead, &tmp(), &Progress::default()).await.is_err(), "kurulum yoksa hata");
    }

    #[tokio::test]
    async fn repairs_corrupt_and_missing_files() {
        let fx = fixture(&FILES, |_, _| {}).await; let root = tmp();
        run(&fx, &root, &Progress::default()).await.unwrap();
        let dir = runtime_dir(&root, COMP);
        std::fs::write(dir.join("lib/modules"), b"BOZUK").unwrap();             // boyut uyuşmuyor
        assert!(!quick_verify(&dir), "bozuk dosya sağlam sayılmamalı");
        std::fs::remove_file(java_exe(&dir)).unwrap();                          // eksik dosya
        // metadata aynı olsa bile eksik/bozuk kurulum onarılmalı
        let java = run(&fx, &root, &Progress::default()).await.unwrap();
        assert!(java.exists()); assert_eq!(std::fs::read(dir.join("lib/modules")).unwrap(), b"modules-data-123");
        assert!(quick_verify(&dir));
    }

    #[tokio::test]
    async fn interrupted_install_resumes_without_redownloading_valid_files() {
        let fx = fixture(&FILES, |_, _| {}).await; let root = tmp(); let dir = runtime_dir(&root, COMP);
        // yarım kalmış kurulum: bir dosya tam, işaretçi yok
        std::fs::create_dir_all(dir.join("lib")).unwrap(); std::fs::write(dir.join("lib/modules"), b"modules-data-123").unwrap();
        run(&fx, &root, &Progress::default()).await.unwrap();
        assert!(!fx.log.lock().unwrap().iter().any(|p| p == "/f/lib/modules"), "tam dosya yeniden indirilmemeli");
        assert!(quick_verify(&dir));
    }

    #[tokio::test]
    async fn rejects_broken_metadata() {
        let root = tmp();
        let bad_json = fixture(&FILES, |r, _| { r.insert("/all.json".into(), b"{bozuk".to_vec()); }).await;
        assert!(run(&bad_json, &root, &Progress::default()).await.unwrap_err().to_string().contains("bozuk"));
        let no_comp = fixture(&FILES, |r, _| { r.insert("/all.json".into(), br#"{"linux":{},"windows-x64":{}}"#.to_vec()); }).await;
        assert!(run(&no_comp, &root, &Progress::default()).await.unwrap_err().to_string().contains(COMP));
        let bad_manifest = fixture(&FILES, |r, _| { r.insert("/manifest.json".into(), br#"{"files":{}}"#.to_vec()); }).await;
        assert!(run(&bad_manifest, &root, &Progress::default()).await.unwrap_err().to_string().contains("doğrulanamadı"));
        assert!(!quick_verify(&runtime_dir(&root, COMP)));
    }

    #[tokio::test]
    async fn rejects_tampered_file_and_leaves_no_marker() {
        let fx = fixture(&FILES, |r, _| { r.insert("/f/lib/modules".into(), b"modules-data-XXX".to_vec()); }).await; let root = tmp();
        assert!(run(&fx, &root, &Progress::default()).await.is_err());
        let dir = runtime_dir(&root, COMP);
        assert!(!dir.join(MARKER).exists() && !quick_verify(&dir));
        assert!(!dir.join("lib/modules").exists(), "hash'i tutmayan dosya diskte kalmamalı");
    }

    #[tokio::test]
    async fn rejects_untrusted_urls_and_path_traversal_in_manifest() {
        let root = tmp();
        // dosya adresi güvenilmeyen host'a işaret ediyor
        let evil = fixture(&FILES, |r, base| {
            let m = String::from_utf8(r["/manifest.json"].clone()).unwrap().replace(&format!("{base}/f/lib/modules"), "http://evil.example/lib/modules").into_bytes();
            let all = String::from_utf8(r["/all.json"].clone()).unwrap();
            let old_sha = sha(&r["/manifest.json"]); let old_len = r["/manifest.json"].len();
            let all = all.replace(&old_sha, &sha(&m)).replace(&format!("\"size\":{old_len}"), &format!("\"size\":{}", m.len()));
            r.insert("/manifest.json".into(), m); r.insert("/all.json".into(), all.into_bytes());
        }).await;
        assert!(run(&evil, &root, &Progress::default()).await.unwrap_err().to_string().contains("reddedildi"));
        // yol geçişi
        let trav = fixture(&FILES, |r, _| {
            let m = br#"{"files":{"../kacis":{"type":"directory"}}}"#.to_vec();
            let all = format!(r#"{{"{}":{{"{COMP}":[{{"manifest":{{"sha1":"{}","size":{},"url":"{}/manifest.json"}},"version":{{"name":"x"}}}}]}}}}"#, platform_key().unwrap(), sha(&m), m.len(), "BASE");
            r.insert("/manifest.json".into(), m); r.insert("/all.json".into(), all.into_bytes());
        }).await;
        // BASE yer tutucusunu gerçek adresle değiştirmek için all.json'u yeniden kur
        let m = br#"{"files":{"../kacis":{"type":"directory"}}}"#.to_vec();
        let fixed = format!(r#"{{"{}":{{"{COMP}":[{{"manifest":{{"sha1":"{}","size":{},"url":"{}/manifest.json"}},"version":{{"name":"x"}}}}]}}}}"#, platform_key().unwrap(), sha(&m), m.len(), trav.base);
        let t2 = fixture(&FILES, move |r, base| { let f = fixed.replace(&trav.base, base); r.insert("/manifest.json".into(), m.clone()); r.insert("/all.json".into(), f.into_bytes()); }).await;
        assert!(run(&t2, &root, &Progress::default()).await.unwrap_err().to_string().contains("Güvensiz"));
        assert!(!root.join("runtime/kacis").exists() && !root.join("kacis").exists());
    }

    #[tokio::test]
    async fn cancelled_install_stops_and_is_not_marked_healthy() {
        let fx = fixture(&FILES, |_, _| {}).await; let root = tmp(); let p = Progress::default(); p.cancel();
        let e = run(&fx, &root, &p).await.unwrap_err();
        assert_eq!(e.to_string(), crate::download::CANCELLED);
        assert!(!quick_verify(&runtime_dir(&root, COMP)));
    }

    /// Gerçek Mojang sunucusuna erişim ister; bu ortamda çalıştırılamadı. Kendi bilgisayarında:
    /// `cargo test real_mojang -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "gerçek Mojang ağı gerekir"]
    async fn real_mojang_metadata_lists_components_for_this_platform() {
        let c = reqwest::Client::new(); let t = Trust::mojang(); let plat = platform_key().unwrap();
        for comp in ["jre-legacy", "java-runtime-gamma", "java-runtime-delta"] {
            let e = fetch_metadata(&c, ALL_JSON, &t, comp, plat).await.unwrap();
            t.check(&e.manifest.url).unwrap();
            println!("{comp}: Java {} · {}", e.version.name, e.manifest.url);
        }
    }

    #[tokio::test]
    #[ignore = "gerçek Mojang ağı gerekir (~50 MB indirir)"]
    async fn real_mojang_download_java_legacy_and_run_it() {
        let root = tmp();
        let java = ensure_runtime(&reqwest::Client::new(), &root, "jre-legacy", ALL_JSON, &Trust::mojang(), &Progress::default()).await.unwrap();
        let out = tokio::process::Command::new(&java).arg("-version").output().await.unwrap();
        let major = crate::launch::parse_java_major(&String::from_utf8_lossy(&out.stderr));
        assert_eq!(major, Some(8));
    }
}
