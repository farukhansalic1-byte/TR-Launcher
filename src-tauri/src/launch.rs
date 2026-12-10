//! Başlatma komutunu kurar ve oyunu çalıştırır. Hesap yoksa Mojang'ın resmî demo modu kullanılır.
use crate::error::{msg, Result};
use crate::install::{version_jar_path, version_json_path};
use crate::mojang::*;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Deserialize)]
pub struct Account { pub name: String, pub uuid: String, pub access_token: String }

#[derive(Clone, Deserialize, Default)]
pub struct LaunchOpts {
    pub java_path: Option<String>,
    pub ram_mb: u32,
    pub jvm_args: Option<String>,
    pub game_dir: Option<String>,
    pub account: Option<Account>,
    /// Profil kimliği: oyun klasörü `instances/<kimlik>` olur (modlar profile özel).
    pub instance: Option<String>,
    /// Seçili Microsoft hesabının UUID'si. Jeton arayüze hiç gelmez; arka uç güvenli depodan çözer.
    pub account_id: Option<String>,
    pub ms_client_id: Option<String>,
    /// Yalnızca testler/ileride açıkça istenen demo için. Varsayılan false: hesap yoksa başlatma REDDEDİLİR, sessizce demo açılmaz.
    #[serde(default)]
    pub demo: bool,
}

pub struct Command { pub java: String, pub args: Vec<String>, pub game_dir: PathBuf, pub natives_dir: PathBuf, pub secret: Option<String> }

fn sep() -> &'static str { if cfg!(windows) { ";" } else { ":" } }

pub fn classpath(root: &Path, vj: &VersionJson, jar_id: &str, features: &HashSet<&str>) -> Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    let mut cp = vec![];
    for lib in &vj.libraries {
        if !rules_allow(&lib.rules, features) { continue; }
        if let Some(r) = resolved_artifact(lib) {
            let p = root.join("libraries").join(crate::install::safe_rel(&r.rel)?);
            if seen.insert(p.clone()) { cp.push(p); }
        }
    }
    cp.push(version_jar_path(root, jar_id));
    Ok(cp)
}

pub fn extract_natives(root: &Path, vj: &VersionJson, natives_dir: &Path, features: &HashSet<&str>) -> Result<()> {
    std::fs::create_dir_all(natives_dir)?;
    for lib in &vj.libraries {
        if !rules_allow(&lib.rules, features) { continue; }
        let Some(art) = native_classifier(lib) else { continue };
        let Some(rel) = &art.path else { continue };
        let file = std::fs::File::open(root.join("libraries").join(crate::install::safe_rel(rel)?))?;
        let mut zip = zip::ZipArchive::new(file)?;
        let exclude: Vec<String> = lib.extract.as_ref().map(|e| e.exclude.clone()).unwrap_or_default();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i)?;
            let Some(name) = f.enclosed_name() else { continue }; // zip-slip koruması
            let n = name.to_string_lossy().replace('\\', "/");
            if f.is_dir() || n.starts_with("META-INF") || exclude.iter().any(|x| n.starts_with(x.as_str())) { continue; }
            let out = natives_dir.join(name.file_name().unwrap_or_default());
            std::io::copy(&mut f, &mut std::fs::File::create(out)?)?;
        }
    }
    Ok(())
}

pub fn build_command(root: &Path, vj: &VersionJson, jar_id: &str, o: &LaunchOpts, natives_dir: &Path, java: String) -> Result<Command> {
    if o.account.is_none() && !o.demo {
        return msg("Oyunu başlatmak için lisanslı bir Microsoft hesabıyla giriş yapmalısın (Hesap sayfası). Demo modu otomatik açılmaz.");
    }
    let demo = o.account.is_none();
    let mut features: HashSet<&str> = HashSet::new();
    if demo { features.insert("is_demo_user"); }

    let game_dir = o.game_dir.as_ref().filter(|s| !s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(|| root.to_path_buf());
    let cp = classpath(root, vj, jar_id, &features)?.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join(sep());

    let (name, uuid, token, utype) = match &o.account {
        Some(a) => (a.name.clone(), a.uuid.clone(), a.access_token.clone(), "msa"),
        None => ("Player".to_string(), "00000000-0000-0000-0000-000000000000".to_string(), "0".to_string(), "legacy"),
    };
    let asset_id = vj.asset_index.as_ref().map(|a| a.id.clone()).or(vj.assets.clone()).unwrap_or_default();
    let s = |p: &Path| p.to_string_lossy().to_string();
    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", name), ("auth_uuid", uuid), ("auth_access_token", token.clone()), ("user_type", utype.into()),
        ("auth_xuid", String::new()), ("clientid", String::new()),
        ("version_name", vj.id.clone()), ("version_type", "TurkiyeCraft".into()),
        ("game_directory", s(&game_dir)), ("assets_root", s(&root.join("assets"))), ("assets_index_name", asset_id),
        ("classpath", cp), ("natives_directory", s(natives_dir)), ("library_directory", s(&root.join("libraries"))),
        ("classpath_separator", sep().into()), ("launcher_name", "TurkiyeCraftLauncher".into()), ("launcher_version", env!("CARGO_PKG_VERSION").into()),
    ]);
    let subst = |a: String| -> String { let mut a = a; for (k, v) in &vars { a = a.replace(&format!("${{{k}}}"), v); } a };

    let (jvm_raw, game_raw): (Vec<String>, Vec<String>) = if let Some(a) = &vj.arguments {
        (flatten_args(&a.jvm, &features), flatten_args(&a.game, &features))
    } else if let Some(m) = &vj.minecraft_arguments {
        (vec!["-Djava.library.path=${natives_directory}".into(), "-cp".into(), "${classpath}".into()], m.split_whitespace().map(String::from).collect())
    } else { return msg("Sürüm JSON'unda argüman bilgisi yok."); };

    let mut args = vec![format!("-Xmx{}M", o.ram_mb.max(512)), format!("-Xms{}M", (o.ram_mb / 4).clamp(256, 1024))];
    if let Some(extra) = &o.jvm_args { args.extend(extra.split_whitespace().map(String::from)); }
    args.extend(jvm_raw.into_iter().map(&subst));
    args.push(vj.main_class.clone());
    args.extend(game_raw.into_iter().map(&subst));
    Ok(Command { java, args, game_dir, natives_dir: natives_dir.to_path_buf(), secret: (!demo).then_some(token) })
}

/// Günlüklere yazılacak komut satırı; erişim jetonu maskelenir.
pub fn redact(cmd: &Command) -> String {
    let mut line = format!("{} {}", cmd.java, cmd.args.join(" "));
    if let Some(t) = &cmd.secret { if !t.is_empty() { line = line.replace(t.as_str(), "***"); } }
    line
}

/// `java -version` çıktısından ana sürümü okur ("1.8.0_402" -> 8, "21.0.1" -> 21).
/// Alt sürecin çıktısını satır satır okur. UTF-8 olmayan baytlar (ör. Türkçe Windows'ta cp1254) hata yerine
/// kayıplı dönüştürülür; okuma asla durmaz, böylece çıktı borusu dolup oyunu kilitlemez.
pub async fn read_lossy_lines<R: tokio::io::AsyncRead + Unpin>(r: R, mut on_line: impl FnMut(String)) {
    use tokio::io::AsyncBufReadExt;
    let mut r = tokio::io::BufReader::new(r);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match r.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => on_line(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
        }
    }
}

pub fn parse_java_major(output: &str) -> Option<u32> {
    let start = output.find('"')? + 1;
    let v = &output[start..start + output[start..].find('"')?];
    let mut parts = v.split(|c| c == '.' || c == '_' || c == '-');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

/// Windows'ta alt süreç için konsol penceresi açılmasını engeller (CREATE_NO_WINDOW); diğer sistemlerde etkisizdir.
pub fn no_window(c: &mut tokio::process::Command) -> &mut tokio::process::Command {
    #[cfg(windows)] { c.creation_flags(0x0800_0000); }
    c
}

pub async fn java_major(java: &str) -> Option<u32> {
    let mut c = tokio::process::Command::new(java);
    c.arg("-version");
    let out = no_window(&mut c).output().await.ok()?;
    parse_java_major(&String::from_utf8_lossy(&out.stderr))
}

/// Sürüm JSON'unu okur; `inheritsFrom` varsa ebeveyni birleştirir. Dönen ikinci değer client jar'ın sürüm kimliğidir.
pub fn load_version(root: &Path, id: &str) -> Result<(VersionJson, String)> {
    if !crate::install::valid_id(id) { return msg("Geçersiz sürüm kimliği."); }
    let read = |i: &str| -> Result<VersionJson> {
        let p = version_json_path(root, i);
        if !p.exists() { return msg(format!("{i} kurulu değil. Önce Sürümler sayfasından kur.")); }
        Ok(serde_json::from_slice(&std::fs::read(p)?)?)
    };
    let child = read(id)?;
    match &child.inherits_from {
        Some(pid) => { if !crate::install::valid_id(pid) { return msg("Geçersiz ebeveyn sürüm."); } let parent = read(pid)?; Ok((merge(&parent, &child), pid.clone())) }
        None => Ok((child, id.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vj(extra: &str) -> VersionJson {
        serde_json::from_str(&format!(r#"{{"id":"1.21.1","mainClass":"net.minecraft.client.main.Main","assetIndex":{{"id":"17","url":"u","sha1":"s","size":1}},
          "libraries":[{{"name":"a:b:1","downloads":{{"artifact":{{"path":"a/b.jar","url":"u","sha1":"s","size":1}}}}}}],{extra}}}"#)).unwrap()
    }
    const MODERN: &str = r#""arguments":{"jvm":["-Djava.library.path=${natives_directory}","-cp","${classpath}"],"game":["--username","${auth_player_name}","--accessToken","${auth_access_token}","--version","${version_name}","--gameDir","${game_directory}","--assetsDir","${assets_root}","--assetIndex","${assets_index_name}",{"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}]}"#;

    #[test]
    fn demo_command_has_flag_and_no_placeholders() {
        let c = build_command(Path::new("/r"), &vj(MODERN), "1.21.1", &LaunchOpts { ram_mb: 4096, demo: true, ..Default::default() }, Path::new("/n"), "java".into()).unwrap();
        assert!(c.args.contains(&"--demo".to_string()));
        assert!(c.args.contains(&"-Xmx4096M".to_string()));
        assert!(!c.args.iter().any(|a| a.contains("${")), "{:?}", c.args);
        let mc = c.args.iter().position(|a| a == "net.minecraft.client.main.Main").unwrap();
        assert!(c.args[..mc].contains(&"-cp".to_string()));
        assert!(c.args.iter().any(|a| a.contains("1.21.1.jar")));
    }

    #[test]
    fn launch_without_account_is_refused_instead_of_silently_running_demo() {
        let r = build_command(Path::new("/r"), &vj(MODERN), "1.21.1", &LaunchOpts { ram_mb: 4096, ..Default::default() }, Path::new("/n"), "java".into());
        let e = r.err().expect("hesapsız başlatma reddedilmeli").to_string();
        assert!(e.contains("Microsoft hesabıyla giriş"), "{e}");
    }

    #[test]
    fn account_command_hides_token_in_logs() {
        let o = LaunchOpts { ram_mb: 2048, account: Some(Account { name: "Ali".into(), uuid: "u-1".into(), access_token: "SECRET123".into() }), ..Default::default() };
        let c = build_command(Path::new("/r"), &vj(MODERN), "1.21.1", &o, Path::new("/n"), "java".into()).unwrap();
        assert!(c.args.contains(&"SECRET123".to_string()));
        assert!(!c.args.contains(&"--demo".to_string()));
        assert!(!redact(&c).contains("SECRET123"));
    }

    #[test]
    fn legacy_arguments_supported() {
        let c = build_command(Path::new("/r"), &vj(r#""minecraftArguments":"--username ${auth_player_name} --version ${version_name}""#), "1.21.1", &LaunchOpts { ram_mb: 1024, demo: true, ..Default::default() }, Path::new("/n"), "java".into()).unwrap();
        assert!(c.args.windows(2).any(|w| w == ["--username", "Player"]));
        assert!(c.args.contains(&"-cp".to_string()));
    }

    #[tokio::test]
    async fn output_pump_survives_non_utf8_and_crlf() {
        // 0xFE = cp1254 'ş', 0xFF geçersiz UTF-8; CRLF satır sonları; sonda satır sonu yok
        let data: &[u8] = b"birinci\r\nikinci \xFE\xFF son\r\n\r\nson satir";
        let mut lines = vec![];
        read_lossy_lines(data, |l| lines.push(l)).await;
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "birinci"); assert!(lines[1].starts_with("ikinci ") && lines[1].ends_with(" son"));
        assert_eq!(lines[2], ""); assert_eq!(lines[3], "son satir");
    }

    #[test]
    fn java_version_parsing() {
        assert_eq!(parse_java_major("openjdk version \"21.0.1\" 2023"), Some(21));
        assert_eq!(parse_java_major("java version \"1.8.0_402\""), Some(8));
        assert_eq!(parse_java_major("garbage"), None);
    }
}
