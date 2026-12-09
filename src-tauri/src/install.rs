//! Vanilla sürüm kurulumu: sürüm JSON'u, client jar, kütüphaneler, asset'ler.
use crate::download::{fetch_all, fetch_file, Job, Progress};
use crate::error::{msg, Result};
use crate::mojang::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const ASSET_BASE: &str = "https://resources.download.minecraft.net";

pub fn versions_dir(root: &Path) -> PathBuf { root.join("versions") }
pub fn version_json_path(root: &Path, id: &str) -> PathBuf { versions_dir(root).join(id).join(format!("{id}.json")) }
pub fn version_jar_path(root: &Path, id: &str) -> PathBuf { versions_dir(root).join(id).join(format!("{id}.jar")) }

/// Sürüm id'si dosya yoluna girdiği için yalnızca güvenli karakterlere izin verilir.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c)) && !id.starts_with('.')
}

/// Kütüphane yolu `..` ile kök dışına çıkamaz.
pub fn safe_rel(p: &str) -> Result<PathBuf> {
    let path = Path::new(p);
    if path.is_absolute() || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return msg(format!("Güvensiz dosya yolu reddedildi: {p}"));
    }
    Ok(path.to_path_buf())
}

pub fn plan_library_jobs(root: &Path, vj: &VersionJson, features: &HashSet<&str>) -> Result<Vec<Job>> {
    let mut jobs = vec![];
    for lib in &vj.libraries {
        if !rules_allow(&lib.rules, features) { continue; }
        if let Some(r) = resolved_artifact(lib) {
            jobs.push(Job { url: r.url, dest: root.join("libraries").join(safe_rel(&r.rel)?), sha1: r.sha1, size: r.size });
        }
        if let Some(n) = native_classifier(lib) {
            if let Some(rel) = &n.path { jobs.push(Job { url: n.url.clone(), dest: root.join("libraries").join(safe_rel(rel)?), sha1: Some(n.sha1.clone()), size: Some(n.size) }); }
        }
    }
    Ok(jobs)
}

pub fn plan_asset_jobs(root: &Path, idx: &AssetIndex, base: &str) -> Vec<Job> {
    let mut seen = HashSet::new();
    idx.objects.values().filter(|o| o.hash.len() == 40 && seen.insert(o.hash.clone())).map(|o| {
        let pre = &o.hash[..2];
        Job { url: format!("{base}/{pre}/{}", o.hash), dest: root.join("assets/objects").join(pre).join(&o.hash), sha1: Some(o.hash.clone()), size: Some(o.size) }
    }).collect()
}

pub async fn install_version(client: &reqwest::Client, root: &Path, id: &str, asset_base: &str, progress: Arc<Progress>) -> Result<()> {
    if !valid_id(id) { return msg("Geçersiz sürüm kimliği."); }
    let manifest = fetch_manifest(client).await?;
    let Some(entry) = manifest.versions.iter().find(|v| v.id == id) else { return msg(format!("{id} sürümü Mojang listesinde yok.")) };

    let json_path = version_json_path(root, id);
    let p0 = Progress::default();
    fetch_file(client, &Job { url: entry.url.clone(), dest: json_path.clone(), sha1: Some(entry.sha1.clone()), size: None }, &p0).await?;
    let vj: VersionJson = serde_json::from_slice(&tokio::fs::read(&json_path).await?)?;
    install_from_json(client, root, &vj, asset_base, progress).await
}

pub async fn install_from_json(client: &reqwest::Client, root: &Path, vj: &VersionJson, asset_base: &str, progress: Arc<Progress>) -> Result<()> {
    let features = HashSet::new();
    let mut jobs = vec![];
    if let Some(c) = vj.downloads.as_ref().and_then(|d| d.client.as_ref()) {
        jobs.push(Job { url: c.url.clone(), dest: version_jar_path(root, &vj.id), sha1: Some(c.sha1.clone()), size: Some(c.size) });
    } else { return msg("Bu sürümün indirilebilir client dosyası yok."); }
    jobs.extend(plan_library_jobs(root, vj, &features)?);

    let Some(ai) = &vj.asset_index else { return msg("Sürümde asset indeksi yok.") };
    if matches!(vj.assets.as_deref(), Some("legacy") | Some("pre-1.6")) {
        return msg("1.7'den eski 'legacy' asset düzeni henüz desteklenmiyor.");
    }
    if !valid_id(&ai.id) { return msg("Geçersiz asset indeks kimliği."); }
    let idx_path = root.join("assets/indexes").join(format!("{}.json", ai.id));
    fetch_file(client, &Job { url: ai.url.clone(), dest: idx_path.clone(), sha1: Some(ai.sha1.clone()), size: Some(ai.size) }, &Progress::default()).await?;
    let idx: AssetIndex = serde_json::from_slice(&tokio::fs::read(&idx_path).await?)?;
    jobs.extend(plan_asset_jobs(root, &idx, asset_base));

    progress.total.store(jobs.iter().map(|j| j.size.unwrap_or(0)).sum(), Ordering::Relaxed);
    fetch_all(client, jobs, 8, &progress).await
}

pub fn list_installed(root: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(versions_dir(root)) else { return vec![] };
    let mut v: Vec<String> = rd.flatten().filter_map(|e| {
        let id = e.file_name().to_string_lossy().to_string();
        let json = std::fs::read(version_json_path(root, &id)).ok()?;
        // Yükleyici sürümlerinin kendi jar'ı yoktur; ebeveyninin jar'ı aranır.
        let parent = serde_json::from_slice::<serde_json::Value>(&json).ok().and_then(|j| j.get("inheritsFrom").and_then(|x| x.as_str()).map(String::from));
        let jar_owner = parent.filter(|p| valid_id(p)).unwrap_or_else(|| id.clone());
        version_jar_path(root, &jar_owner).exists().then_some(id)
    }).collect();
    v.sort();
    v
}

pub fn uninstall(root: &Path, id: &str) -> Result<()> {
    if !valid_id(id) { return msg("Geçersiz sürüm kimliği."); }
    let dir = versions_dir(root).join(id);
    if dir.exists() { std::fs::remove_dir_all(dir)?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_validation() {
        assert!(valid_id("1.21.1")); assert!(valid_id("fabric-loader-0.16.0-1.21.1"));
        assert!(!valid_id("../x")); assert!(!valid_id("a/b")); assert!(!valid_id("")); assert!(!valid_id(".hidden"));
    }
    #[test]
    fn path_traversal_rejected() {
        assert!(safe_rel("org/lwjgl/a.jar").is_ok());
        assert!(safe_rel("../evil").is_err());
        assert!(safe_rel("a/../../evil").is_err());
    }
    #[test]
    fn plans_libraries_with_rules() {
        let vj: VersionJson = serde_json::from_str(&format!(r#"{{"id":"t","mainClass":"m","libraries":[
          {{"name":"a:b:1","downloads":{{"artifact":{{"path":"a/b/1/b-1.jar","url":"http://x/b.jar","sha1":"{s}","size":3}}}}}},
          {{"name":"c:d:1","rules":[{{"action":"allow","os":{{"name":"nonexistent-os"}}}}],"downloads":{{"artifact":{{"path":"c/d.jar","url":"http://x/d.jar","sha1":"{s}","size":3}}}}}}
        ]}}"#, s = "0".repeat(40))).unwrap();
        let jobs = plan_library_jobs(Path::new("/r"), &vj, &HashSet::new()).unwrap();
        assert_eq!(jobs.len(), 1);
        assert!(jobs[0].dest.ends_with("libraries/a/b/1/b-1.jar"));
    }
    #[test]
    fn plans_asset_urls_and_dedups() {
        let h = "ab".to_string() + &"c".repeat(38);
        let idx: AssetIndex = serde_json::from_str(&format!(r#"{{"objects":{{"x":{{"hash":"{h}","size":5}},"y":{{"hash":"{h}","size":5}},"bad":{{"hash":"zz","size":1}}}}}}"#)).unwrap();
        let jobs = plan_asset_jobs(Path::new("/r"), &idx, "http://a");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].url, format!("http://a/ab/{h}"));
    }

    #[tokio::test]
    async fn end_to_end_install_against_local_server() {
        use sha1::{Digest, Sha1};
        use std::collections::HashMap;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let sha = |b: &[u8]| hex::encode(Sha1::digest(b));
        let client_jar: &[u8] = b"client-bytes";
        let lib_jar: &[u8] = b"lib-bytes";
        let asset: &[u8] = b"asset-bytes";
        let ah = sha(asset);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let idx = format!(r#"{{"objects":{{"icons/a.png":{{"hash":"{ah}","size":{}}}}}}}"#, asset.len());
        let mut routes: HashMap<String, Vec<u8>> = HashMap::new();
        routes.insert("/client.jar".into(), client_jar.to_vec());
        routes.insert("/lib.jar".into(), lib_jar.to_vec());
        routes.insert("/idx.json".into(), idx.clone().into_bytes());
        routes.insert(format!("/{}/{}", &ah[..2], ah), asset.to_vec());
        tokio::spawn(async move {
            loop {
                let (mut sck, _) = l.accept().await.unwrap();
                let routes = routes.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = sck.read(&mut buf).await.unwrap_or(0);
                    let path = String::from_utf8_lossy(&buf[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (code, body) = match routes.get(&path) { Some(b) => ("200 OK", b.clone()), None => ("404 Not Found", vec![]) };
                    let _ = sck.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                    let _ = sck.write_all(&body).await;
                });
            }
        });
        let vj: VersionJson = serde_json::from_str(&format!(r#"{{"id":"9.9","mainClass":"M","assets":"idx","assetIndex":{{"id":"idx","url":"{base}/idx.json","sha1":"{}","size":{}}},
            "downloads":{{"client":{{"url":"{base}/client.jar","sha1":"{}","size":{}}}}},
            "libraries":[{{"name":"x:y:1","downloads":{{"artifact":{{"path":"x/y/1/y-1.jar","url":"{base}/lib.jar","sha1":"{}","size":{}}}}}}}],
            "minecraftArguments":"--version ${{version_name}}"}}"#, sha(idx.as_bytes()), idx.len(), sha(client_jar), client_jar.len(), sha(lib_jar), lib_jar.len())).unwrap();
        let root = std::env::temp_dir().join(format!("trl-e2e-{}", uuid::Uuid::new_v4()));
        let p = Arc::new(Progress::default());
        install_from_json(&reqwest::Client::new(), &root, &vj, &base, p.clone()).await.unwrap();
        assert_eq!(std::fs::read(version_jar_path(&root, "9.9")).unwrap(), client_jar);
        assert_eq!(std::fs::read(root.join("libraries/x/y/1/y-1.jar")).unwrap(), lib_jar);
        assert_eq!(std::fs::read(root.join("assets/objects").join(&ah[..2]).join(&ah)).unwrap(), asset);
        assert_eq!(p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
    }
}
