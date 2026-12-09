//! Fabric, Quilt (profil tabanlı) ve Forge, NeoForge (resmî yükleyici tabanlı) kurulumu.
use crate::download::{fetch_all, fetch_file, Job, Progress};
use crate::error::{msg, Result};
use crate::install::{self, plan_library_jobs, valid_id, version_json_path};
use crate::mojang::VersionJson;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Kind { Fabric, Quilt, Forge, NeoForge }

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3";
pub const FORGE_PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
pub const FORGE_META: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
pub const NEO_VERSIONS: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
pub const NEO_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";

async fn ensure_vanilla(client: &reqwest::Client, root: &Path, mc: &str, asset_base: &str, p: Arc<Progress>) -> Result<()> {
    if !valid_id(mc) { return msg("Geçersiz Minecraft sürümü."); }
    if !install::list_installed(root).iter().any(|i| i == mc) {
        install::install_version(client, root, mc, asset_base, p).await?;
    }
    Ok(())
}

fn is_stable(v: &str) -> bool { let l = v.to_lowercase(); !["beta", "alpha", "rc", "pre", "snapshot"].iter().any(|t| l.contains(t)) }

#[derive(Deserialize)] struct LoaderEntry { loader: LoaderInfo }
#[derive(Deserialize)] struct LoaderInfo { version: String, stable: Option<bool> }

/// Fabric/Quilt için bu Minecraft sürümüne uygun en yeni kararlı yükleyici sürümü.
pub async fn latest_profile_loader(client: &reqwest::Client, meta: &str, mc: &str) -> Result<String> {
    if !valid_id(mc) { return msg("Geçersiz Minecraft sürümü."); }
    let list: Vec<LoaderEntry> = client.get(format!("{meta}/versions/loader/{mc}")).send().await?.error_for_status()?.json().await?;
    let pick = list.iter().find(|e| e.loader.stable == Some(true)).or_else(|| list.iter().find(|e| is_stable(&e.loader.version))).or(list.first());
    match pick { Some(e) => Ok(e.loader.version.clone()), None => msg(format!("{mc} için bu yükleyici sürümü yok.")) }
}

pub async fn install_profile_loader(client: &reqwest::Client, root: &Path, meta: &str, mc: &str, loader: Option<String>, asset_base: &str, p: Arc<Progress>) -> Result<String> {
    ensure_vanilla(client, root, mc, asset_base, p.clone()).await?;
    let ver = match loader { Some(v) => v, None => latest_profile_loader(client, meta, mc).await? };
    if !valid_id(&ver) { return msg("Geçersiz yükleyici sürümü."); }
    let bytes = client.get(format!("{meta}/versions/loader/{mc}/{ver}/profile/json")).send().await?.error_for_status()?.bytes().await?;
    let vj: VersionJson = serde_json::from_slice(&bytes)?;
    if !valid_id(&vj.id) { return msg("Yükleyici profilinin kimliği geçersiz."); }
    if vj.inherits_from.as_deref() != Some(mc) { return msg("Yükleyici profili beklenen Minecraft sürümüne bağlı değil."); }
    let path = version_json_path(root, &vj.id);
    if let Some(d) = path.parent() { tokio::fs::create_dir_all(d).await?; }
    tokio::fs::write(&path, &bytes).await?;
    let jobs = plan_library_jobs(root, &vj, &HashSet::new())?;
    p.total.fetch_add(jobs.iter().map(|j| j.size.unwrap_or(0)).sum::<u64>(), Ordering::Relaxed);
    fetch_all(client, jobs, 8, &p).await?;
    Ok(vj.id)
}

fn num_key(v: &str) -> Vec<u32> { v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect() }

/// `maven-metadata.xml` içindeki `<version>` kayıtlarından bu Minecraft sürümünün en yeni Forge sürümü.
pub fn forge_latest_from_metadata(xml: &str, mc: &str) -> Option<String> {
    let prefix = format!("{mc}-");
    xml.split("<version>").skip(1).filter_map(|c| c.split("</version>").next())
        .filter_map(|v| v.trim().strip_prefix(prefix.as_str()).map(String::from))
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_+".contains(c)))
        .max_by_key(|v| num_key(v))
}

/// Forge: önerilen sürüm (promotions_slim.json); o alınamazsa ya da bu sürüm için yoksa maven-metadata.xml'deki en yeni sürüm.
pub async fn forge_version(client: &reqwest::Client, promos_url: &str, meta_url: &str, mc: &str) -> Result<String> {
    #[derive(Deserialize)] struct Promos { promos: std::collections::HashMap<String, String> }
    if !valid_id(mc) { return msg("Geçersiz Minecraft sürümü."); }
    if let Ok(resp) = client.get(promos_url).send().await {
        if let Ok(pr) = resp.error_for_status() {
            if let Ok(pr) = pr.json::<Promos>().await {
                if let Some(v) = pr.promos.get(&format!("{mc}-recommended")).or_else(|| pr.promos.get(&format!("{mc}-latest"))) { return Ok(v.clone()); }
            }
        }
    }
    let xml = client.get(meta_url).send().await?.error_for_status()?.text().await?;
    forge_latest_from_metadata(&xml, mc).map_or_else(|| msg(format!("Forge, {mc} için sürüm yayımlamamış.")), Ok)
}

/// NeoForge sürümü "21.1.172" -> Minecraft "1.21.1"; "21.0.5" -> "1.21".
pub fn neoforge_mc(v: &str) -> Option<String> {
    let mut it = v.split('.');
    let (a, b): (u32, u32) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    Some(if b == 0 { format!("1.{a}") } else { format!("1.{a}.{b}") })
}

pub async fn neoforge_version(client: &reqwest::Client, versions_url: &str, mc: &str) -> Result<String> {
    #[derive(Deserialize)] struct V { versions: Vec<String> }
    let v: V = client.get(versions_url).send().await?.error_for_status()?.json().await?;
    let key = |s: &String| -> Vec<u32> { s.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect() };
    v.versions.iter().filter(|s| is_stable(s) && neoforge_mc(s).as_deref() == Some(mc)).max_by_key(|s| key(s)).cloned()
        .map_or_else(|| msg(format!("NeoForge, {mc} için kararlı sürüm yayımlamamış.")), Ok)
}

fn version_dirs(root: &Path) -> HashSet<String> {
    std::fs::read_dir(root.join("versions")).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default()
}

/// Resmî yükleyici jar'ını indirir (Maven .sha1 dosyasıyla doğrular) ve başsız çalıştırır. Yeni sürüm kimliğini döndürür.
pub async fn run_installer(client: &reqwest::Client, root: &Path, installer_url: &str, java: &str) -> Result<String> {
    let name = installer_url.rsplit('/').next().filter(|n| n.ends_with(".jar") && valid_id(n)).ok_or_else(|| crate::error::Error::Msg("Geçersiz yükleyici adresi.".into()))?;
    let sha_txt = client.get(format!("{installer_url}.sha1")).send().await?.error_for_status()?.text().await?;
    let sha1: String = sha_txt.trim().chars().take(40).collect();
    if sha1.len() != 40 || !sha1.chars().all(|c| c.is_ascii_hexdigit()) { return msg("Yükleyici özeti (sha1) okunamadı; güvenlik için kurulum durduruldu."); }
    let jar = root.join("installers").join(name);
    fetch_file(client, &Job { url: installer_url.into(), dest: jar.clone(), sha1: Some(sha1), size: None }, &Progress::default()).await?;

    tokio::fs::create_dir_all(root).await?;
    let lp = root.join("launcher_profiles.json");
    if !lp.exists() { tokio::fs::write(&lp, br#"{"profiles":{},"version":3}"#).await?; }
    let before = version_dirs(root);
    let mut cmd = tokio::process::Command::new(java);
    cmd.arg("-jar").arg(&jar).arg("--installClient").arg(root).current_dir(root);
    crate::launch::no_window(&mut cmd);
    let out = tokio::time::timeout(std::time::Duration::from_secs(900), cmd.output()).await
        .map_err(|_| crate::error::Error::Msg("Yükleyici 15 dakikada bitmedi.".into()))??;
    if !out.status.success() {
        let tail: String = String::from_utf8_lossy(&[out.stdout.as_slice(), out.stderr.as_slice()].concat()).lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        return msg(format!("Yükleyici başarısız oldu (kod {:?}):\n{tail}", out.status.code()));
    }
    let after = version_dirs(root);
    let new: Vec<_> = after.difference(&before).filter(|d| version_json_path(root, d).exists()).cloned().collect();
    match new.as_slice() {
        [one] => Ok(one.clone()),
        [] => msg("Yükleyici bitti ama yeni sürüm klasörü bulunamadı (zaten kurulu olabilir)."),
        _ => msg("Yükleyici birden fazla sürüm oluşturdu; hangisinin kullanılacağı belirsiz."),
    }
}

pub fn forge_installer_url(mc: &str, v: &str) -> String { format!("{FORGE_MAVEN}/{mc}-{v}/forge-{mc}-{v}-installer.jar") }
pub fn neoforge_installer_url(v: &str) -> String { format!("{NEO_MAVEN}/{v}/neoforge-{v}-installer.jar") }

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use std::collections::HashMap;

    async fn serve(routes: HashMap<String, Vec<u8>>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap(); let routes = routes.clone();
            tokio::spawn(async move {
                let mut b = [0u8; 4096]; let n = s.read(&mut b).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&b[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                let (code, body) = match routes.get(&path) { Some(x) => ("200 OK", x.clone()), None => ("404 Not Found", vec![]) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }});
        base
    }
    fn sha(b: &[u8]) -> String { use sha1::{Digest, Sha1}; hex::encode(Sha1::digest(b)) }
    fn tmp() -> std::path::PathBuf { std::env::temp_dir().join(format!("trl-ld-{}", uuid::Uuid::new_v4())) }

    #[test]
    fn neoforge_mapping() {
        assert_eq!(neoforge_mc("21.1.172").unwrap(), "1.21.1"); assert_eq!(neoforge_mc("21.0.5").unwrap(), "1.21");
        assert!(neoforge_mc("abc").is_none());
    }

    #[tokio::test]
    async fn picks_stable_loader_and_installs_fabric_like_profile() {
        let lib: &[u8] = b"fake-lib";
        let root = tmp();
        // Vanilla zaten kurulu (indirme gerektirmesin)
        std::fs::create_dir_all(root.join("versions/1.21.1")).unwrap();
        std::fs::write(root.join("versions/1.21.1/1.21.1.json"), b"{}").unwrap();
        std::fs::write(root.join("versions/1.21.1/1.21.1.jar"), b"x").unwrap();
        let mut r = HashMap::new();
        r.insert("/versions/loader/1.21.1".to_string(), br#"[{"loader":{"version":"0.17.0-beta.1","stable":false}},{"loader":{"version":"0.16.9","stable":true}}]"#.to_vec());
        r.insert("/versions/loader/1.21.1/0.16.9/profile/json".to_string(), format!(r#"{{"id":"fabric-loader-0.16.9-1.21.1","inheritsFrom":"1.21.1","mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient","libraries":[{{"name":"net.fabricmc:fabric-loader:0.16.9","url":"http://MAVEN/","sha1":"{}","size":{}}}]}}"#, sha(lib), lib.len()).into_bytes());
        // sunucu adresi önceden bilinmediği için iki aşamalı: önce boş sunucu adresini al
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let addr = l.local_addr().unwrap(); drop(l);
        let base = format!("http://{addr}");
        let prof = String::from_utf8(r["/versions/loader/1.21.1/0.16.9/profile/json"].clone()).unwrap().replace("http://MAVEN/", &format!("{base}/maven/"));
        r.insert("/versions/loader/1.21.1/0.16.9/profile/json".into(), prof.into_bytes());
        r.insert("/maven/net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar".into(), lib.to_vec());
        let l = tokio::net::TcpListener::bind(addr).await.unwrap();
        let routes = r.clone();
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap(); let routes = routes.clone();
            tokio::spawn(async move {
                let mut b = [0u8; 4096]; let n = s.read(&mut b).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&b[..n]).split_whitespace().nth(1).unwrap_or("/").to_string();
                let (code, body) = match routes.get(&path) { Some(x) => ("200 OK", x.clone()), None => ("404 Not Found", vec![]) };
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }});
        let c = reqwest::Client::new();
        assert_eq!(latest_profile_loader(&c, &base, "1.21.1").await.unwrap(), "0.16.9");
        let id = install_profile_loader(&c, &root, &base, "1.21.1", None, &base, Arc::new(Progress::default())).await.unwrap();
        assert_eq!(id, "fabric-loader-0.16.9-1.21.1");
        assert!(version_json_path(&root, &id).exists());
        assert_eq!(std::fs::read(root.join("libraries/net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar")).unwrap(), lib);
    }

    #[tokio::test]
    async fn rejects_profile_for_wrong_minecraft_version() {
        let root = tmp();
        std::fs::create_dir_all(root.join("versions/1.21.1")).unwrap();
        std::fs::write(root.join("versions/1.21.1/1.21.1.json"), b"{}").unwrap();
        std::fs::write(root.join("versions/1.21.1/1.21.1.jar"), b"x").unwrap();
        let mut r = HashMap::new();
        r.insert("/versions/loader/1.21.1/9.9/profile/json".to_string(), br#"{"id":"evil","inheritsFrom":"1.20","mainClass":"m"}"#.to_vec());
        let base = serve(r).await;
        let e = install_profile_loader(&reqwest::Client::new(), &root, &base, "1.21.1", Some("9.9".into()), &base, Arc::new(Progress::default())).await;
        assert!(e.is_err());
        let e2 = install_profile_loader(&reqwest::Client::new(), &root, &base, "1.21.1", Some("../x".into()), &base, Arc::new(Progress::default())).await;
        assert!(e2.is_err());
    }

    #[tokio::test]
    async fn forge_promos_with_metadata_fallback_and_neoforge_versions() {
        let mut r = HashMap::new();
        r.insert("/promos".to_string(), br#"{"promos":{"1.21.1-latest":"52.0.40","1.21.1-recommended":"52.0.2","1.20.1-latest":"47.3.0"}}"#.to_vec());
        r.insert("/meta".to_string(), b"<metadata><versioning><versions><version>1.21.1-52.0.2</version><version>1.21.1-52.0.40</version><version>1.21.1-52.0.9</version><version>1.21-51.0.33</version><version>1.8.9-11.15.1.2318-1.8.9</version></versions></versioning></metadata>".to_vec());
        r.insert("/neo".to_string(), br#"{"versions":["21.1.9","21.1.172","21.1.173-beta","21.0.5","20.4.100"]}"#.to_vec());
        let base = serve(r).await; let c = reqwest::Client::new();
        let (promos, meta) = (format!("{base}/promos"), format!("{base}/meta"));
        assert_eq!(forge_version(&c, &promos, &meta, "1.21.1").await.unwrap(), "52.0.2", "önerilen sürüm tercih edilir");
        assert_eq!(forge_version(&c, &promos, &meta, "1.20.1").await.unwrap(), "47.3.0");
        // promosyon dosyasında yok -> metadata'dan en yeni (sayısal sıralama: 52.0.40 > 52.0.9)
        assert_eq!(forge_version(&c, &promos, &meta, "1.21").await.unwrap(), "51.0.33");
        // promosyon adresi çöktü -> yedek
        let dead = format!("{base}/yok");
        assert_eq!(forge_version(&c, &dead, &meta, "1.21.1").await.unwrap(), "52.0.40");
        assert_eq!(forge_version(&c, &dead, &meta, "1.8.9").await.unwrap(), "11.15.1.2318-1.8.9", "eski biçim: tam sürüm dizisi korunur");
        assert!(forge_version(&c, &promos, &meta, "1.0").await.is_err());
        assert_eq!(neoforge_version(&c, &format!("{base}/neo"), "1.21.1").await.unwrap(), "21.1.172");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn runs_installer_with_checksum_and_detects_new_version() {
        use std::os::unix::fs::PermissionsExt;
        let root = tmp(); std::fs::create_dir_all(&root).unwrap();
        // sahte "java": -jar X --installClient DIR -> DIR/versions/forge-test/forge-test.json oluşturur
        let fake = root.join("fakejava");
        std::fs::write(&fake, "#!/bin/sh\nmkdir -p \"$4/versions/forge-test\" && echo '{}' > \"$4/versions/forge-test/forge-test.json\"\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let jar = b"jar-bytes".to_vec();
        let mut r = HashMap::new();
        r.insert("/i/forge-test-installer.jar".to_string(), jar.clone());
        r.insert("/i/forge-test-installer.jar.sha1".to_string(), sha(&jar).into_bytes());
        let base = serve(r).await; let c = reqwest::Client::new();
        let id = run_installer(&c, &root, &format!("{base}/i/forge-test-installer.jar"), fake.to_str().unwrap()).await.unwrap();
        assert_eq!(id, "forge-test");
        // yanlış sha1 -> reddedilir
        let mut r2 = HashMap::new();
        r2.insert("/i/x-installer.jar".to_string(), jar);
        r2.insert("/i/x-installer.jar.sha1".to_string(), "0".repeat(40).into_bytes());
        let base2 = serve(r2).await;
        assert!(run_installer(&c, &tmp(), &format!("{base2}/i/x-installer.jar"), fake.to_str().unwrap()).await.is_err());
    }
}
