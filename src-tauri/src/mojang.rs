//! Mojang sürüm manifesti, sürüm JSON'u ve kural (rules) değerlendirmesi.
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const MANIFEST_URL_FALLBACK: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latest { pub release: String, pub snapshot: String }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest { pub latest: Latest, pub versions: Vec<ManifestVersion> }

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct OsRule { pub name: Option<String>, pub arch: Option<String> }
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum OneOrMany { One(String), Many(Vec<String>) }
impl OneOrMany {
    pub fn into_vec(self) -> Vec<String> { match self { Self::One(s) => vec![s], Self::Many(v) => v } }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Arg { Plain(String), Ruled { rules: Vec<Rule>, value: OneOrMany } }

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Arguments { #[serde(default)] pub game: Vec<Arg>, #[serde(default)] pub jvm: Vec<Arg> }

#[derive(Debug, Clone, Deserialize)]
pub struct Artifact { pub path: Option<String>, pub url: String, pub sha1: String, pub size: u64 }
#[derive(Debug, Clone, Deserialize, Default)]
pub struct LibDownloads { pub artifact: Option<Artifact>, pub classifiers: Option<HashMap<String, Artifact>> }
#[derive(Debug, Clone, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: LibDownloads,
    pub rules: Option<Vec<Rule>>,
    pub natives: Option<HashMap<String, String>>,
    pub extract: Option<Extract>,
    /// Maven depo adresi (Fabric/Quilt profillerinde)
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Extract { #[serde(default)] pub exclude: Vec<String> }

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexRef { pub id: String, pub url: String, pub sha1: String, pub size: u64 }
#[derive(Debug, Clone, Deserialize)]
pub struct ClientDl { pub url: String, pub sha1: String, pub size: u64 }
#[derive(Debug, Clone, Deserialize)]
pub struct VersionDownloads { pub client: Option<ClientDl> }
#[derive(Debug, Clone, Deserialize)]
pub struct JavaVersion { pub component: String, #[serde(rename = "majorVersion")] pub major: u32 }

#[derive(Debug, Clone, Deserialize)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "assetIndex")]
    pub asset_index: Option<AssetIndexRef>,
    pub assets: Option<String>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    pub downloads: Option<VersionDownloads>,
    pub arguments: Option<Arguments>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject { pub hash: String, pub size: u64 }
#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndex { pub objects: HashMap<String, AssetObject> }

pub fn os_name() -> &'static str {
    if cfg!(target_os = "windows") { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" }
}
pub fn os_arch() -> &'static str {
    if cfg!(target_arch = "x86") { "x86" } else { "x86_64" }
}

/// Mojang kural mantığı: kural yoksa izin ver; varsa son eşleşen kural kazanır.
pub fn rules_allow(rules: &Option<Vec<Rule>>, features: &HashSet<&str>) -> bool {
    let Some(rules) = rules else { return true };
    if rules.is_empty() { return true; }
    let mut allowed = false;
    for r in rules {
        let os_ok = r.os.as_ref().map_or(true, |o| {
            o.name.as_deref().map_or(true, |n| n == os_name()) && o.arch.as_deref().map_or(true, |a| a == os_arch())
        });
        let feat_ok = r.features.as_ref().map_or(true, |f| f.iter().all(|(k, v)| features.contains(k.as_str()) == *v));
        if os_ok && feat_ok { allowed = r.action == "allow"; }
    }
    allowed
}

pub fn flatten_args(args: &[Arg], features: &HashSet<&str>) -> Vec<String> {
    let mut out = vec![];
    for a in args {
        match a {
            Arg::Plain(s) => out.push(s.clone()),
            Arg::Ruled { rules, value } => {
                if rules_allow(&Some(rules.clone()), features) { out.extend(value.clone().into_vec()); }
            }
        }
    }
    out
}

/// "grup:isim:sürüm[:sınıflandırıcı]" -> "grup/isim/sürüm/isim-sürüm[-sınıflandırıcı].jar"
pub fn maven_path(name: &str) -> Option<String> {
    let name = name.split('@').next()?;
    let p: Vec<&str> = name.split(':').collect();
    if p.len() < 3 || p.iter().any(|x| x.is_empty() || x.contains("..") || x.contains('/')) { return None; }
    let cls = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!("{}/{}/{}/{}-{}{}.jar", p[0].replace('.', "/"), p[1], p[2], p[1], p[2], cls))
}

pub struct Resolved { pub rel: String, pub url: String, pub sha1: Option<String>, pub size: Option<u64> }

/// Kütüphanenin ana dosyasını çözer: Mojang `artifact` ya da Maven adı + depo adresi.
pub fn resolved_artifact(lib: &Library) -> Option<Resolved> {
    if let Some(a) = &lib.downloads.artifact {
        let rel = a.path.clone().or_else(|| maven_path(&lib.name))?;
        return Some(Resolved { rel, url: a.url.clone(), sha1: Some(a.sha1.clone()), size: Some(a.size) });
    }
    let rel = maven_path(&lib.name)?;
    let base = lib.url.clone().unwrap_or_else(|| "https://libraries.minecraft.net/".into());
    let url = format!("{}{}{}", base, if base.ends_with('/') { "" } else { "/" }, rel);
    Some(Resolved { rel, url, sha1: lib.sha1.clone(), size: lib.size })
}

/// Çocuk (yükleyici) sürümünü ebeveyn (vanilla) üzerine bindirir.
pub fn merge(parent: &VersionJson, child: &VersionJson) -> VersionJson {
    let mut seen = HashSet::new();
    let key = |n: &str| { let p: Vec<&str> = n.split(':').collect(); if p.len() >= 2 { format!("{}:{}:{}", p[0], p[1], p.get(3).unwrap_or(&"")) } else { n.to_string() } };
    let libraries = child.libraries.iter().chain(parent.libraries.iter()).filter(|l| seen.insert(key(&l.name))).cloned().collect();
    let args = |a: &Option<Arguments>| a.clone().unwrap_or_default();
    let (pa, ca) = (args(&parent.arguments), args(&child.arguments));
    let arguments = if parent.arguments.is_some() || child.arguments.is_some() {
        Some(Arguments { jvm: [pa.jvm, ca.jvm].concat(), game: [pa.game, ca.game].concat() })
    } else { None };
    VersionJson {
        id: child.id.clone(), inherits_from: None, main_class: child.main_class.clone(),
        asset_index: child.asset_index.clone().or(parent.asset_index.clone()), assets: child.assets.clone().or(parent.assets.clone()),
        java_version: child.java_version.clone().or(parent.java_version.clone()), libraries,
        downloads: child.downloads.clone().or(parent.downloads.clone()), arguments,
        minecraft_arguments: child.minecraft_arguments.clone().or(parent.minecraft_arguments.clone()),
    }
}

pub fn native_classifier(lib: &Library) -> Option<Artifact> {
    let key = lib.natives.as_ref()?.get(os_name())?.replace("${arch}", if cfg!(target_pointer_width = "64") { "64" } else { "32" });
    lib.downloads.classifiers.as_ref()?.get(&key).cloned()
}

pub async fn fetch_manifest(client: &reqwest::Client) -> Result<Manifest> {
    fetch_manifest_from(client, &[MANIFEST_URL, MANIFEST_URL_FALLBACK]).await
}

/// Adresleri sırayla dener; ilk başarılı yanıtı döndürür.
pub async fn fetch_manifest_from(client: &reqwest::Client, urls: &[&str]) -> Result<Manifest> {
    let mut last = None;
    for u in urls {
        let r: Result<Manifest> = async { Ok(client.get(*u).send().await?.error_for_status()?.json().await?) }.await;
        match r { Ok(m) => return Ok(m), Err(e) => last = Some(e) }
    }
    Err(last.unwrap_or_else(|| crate::error::Error::Msg("Sürüm listesi adresi yok.".into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(json: &str) -> Option<Vec<Rule>> { Some(serde_json::from_str(json).unwrap()) }

    #[tokio::test]
    async fn manifest_falls_back_to_second_url() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { loop {
            let (mut s, _) = l.accept().await.unwrap();
            tokio::spawn(async move {
                let mut b = [0u8; 2048]; let n = s.read(&mut b).await.unwrap_or(0);
                let ok = String::from_utf8_lossy(&b[..n]).contains("GET /iyi ");
                let body: &[u8] = if ok { br#"{"latest":{"release":"1.21.1","snapshot":"s"},"versions":[]}"# } else { b"" };
                let _ = s.write_all(format!("HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if ok { "200 OK" } else { "503 Service Unavailable" }, body.len()).as_bytes()).await;
                let _ = s.write_all(body).await;
            });
        }});
        let c = reqwest::Client::new();
        let m = fetch_manifest_from(&c, &[&format!("{base}/bozuk"), &format!("{base}/iyi")]).await.unwrap();
        assert_eq!(m.latest.release, "1.21.1");
        assert!(fetch_manifest_from(&c, &[&format!("{base}/bozuk")]).await.is_err());
    }

    #[test]
    fn maven_paths() {
        assert_eq!(maven_path("org.ow2.asm:asm:9.7.1").unwrap(), "org/ow2/asm/asm/9.7.1/asm-9.7.1.jar");
        assert_eq!(maven_path("a.b:c:1:natives-windows").unwrap(), "a/b/c/1/c-1-natives-windows.jar");
        assert!(maven_path("a:b").is_none()); assert!(maven_path("../x:y:1").is_none());
    }

    #[test]
    fn merge_child_over_parent() {
        let parent: VersionJson = serde_json::from_str(r#"{"id":"1.21.1","mainClass":"vanilla.Main","assetIndex":{"id":"17","url":"u","sha1":"s","size":1},"libraries":[{"name":"a:lib:1"},{"name":"asm:asm:1"}],"arguments":{"game":["--p"],"jvm":["-Dp"]}}"#).unwrap();
        let child: VersionJson = serde_json::from_str(r#"{"id":"fabric-loader-0.16-1.21.1","inheritsFrom":"1.21.1","mainClass":"knot.Main","libraries":[{"name":"asm:asm:2","url":"https://m/"}],"arguments":{"game":["--c"],"jvm":["-Dc"]}}"#).unwrap();
        let m = merge(&parent, &child);
        assert_eq!(m.id, "fabric-loader-0.16-1.21.1"); assert_eq!(m.main_class, "knot.Main");
        assert_eq!(m.asset_index.unwrap().id, "17");
        let names: Vec<_> = m.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["asm:asm:2", "a:lib:1"], "çocuk kütüphane öncelikli, aynı grup:isim tekrarsız");
        let a = m.arguments.unwrap(); assert_eq!(a.game, vec![Arg::Plain("--p".into()), Arg::Plain("--c".into())]);
    }

    #[test]
    fn no_rules_allows() { assert!(rules_allow(&None, &HashSet::new())); }

    #[test]
    fn os_rule_last_match_wins() {
        let r = rule(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#);
        let expected = os_name() != "osx";
        assert_eq!(rules_allow(&r, &HashSet::new()), expected);
    }

    #[test]
    fn feature_rule() {
        let r = rule(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#);
        assert!(!rules_allow(&r, &HashSet::new()));
        assert!(rules_allow(&r, &HashSet::from(["is_demo_user"])));
    }

    #[test]
    fn parses_modern_args() {
        let v: VersionJson = serde_json::from_str(r#"{"id":"x","mainClass":"m","arguments":{"game":["--a",{"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],"jvm":[{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":["-Dw=1"]},"-cp","${classpath}"]}}"#).unwrap();
        let a = v.arguments.unwrap();
        assert_eq!(flatten_args(&a.game, &HashSet::new()), vec!["--a"]);
        assert_eq!(flatten_args(&a.game, &HashSet::from(["is_demo_user"])), vec!["--a", "--demo"]);
        let jvm = flatten_args(&a.jvm, &HashSet::new());
        assert_eq!(jvm.contains(&"-Dw=1".to_string()), os_name() == "windows");
    }
}
