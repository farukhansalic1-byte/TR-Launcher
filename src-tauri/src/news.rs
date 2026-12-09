//! Mojang Java sürüm notları (ana ekran haberleri). Rust tarafında çekilir: WebView CSP/CORS'a bağımlı olmaz.
use crate::error::Result;
use serde::Serialize;

pub const NEWS_URL: &str = "https://launchercontent.mojang.com/v2/javaPatchNotes.json";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct News { pub title: String, pub version: String, pub kind: String, pub date: Option<String> }

/// Beklenmeyen/eksik alanlı kayıtları atlayarak en fazla `max` haber döndürür.
pub fn parse_news(v: &serde_json::Value, max: usize) -> Vec<News> {
    v.get("entries").and_then(|e| e.as_array()).map(|a| a.iter().filter_map(|e| {
        let s = |k: &str| e.get(k).and_then(|x| x.as_str()).map(String::from);
        Some(News { title: s("title")?, version: s("version")?, kind: s("type").unwrap_or_else(|| "release".into()), date: s("date") })
    }).take(max).collect()).unwrap_or_default()
}

pub async fn fetch_news(client: &reqwest::Client, url: &str) -> Result<Vec<News>> {
    let v: serde_json::Value = client.get(url).send().await?.error_for_status()?.json().await?;
    Ok(parse_news(&v, 4))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_entries_and_skips_malformed() {
        let v: serde_json::Value = serde_json::from_str(r#"{"version":1,"entries":[
          {"title":"Minecraft 1.21.1","type":"release","version":"1.21.1","date":"2024-08-08T00:00:00Z","image":{"url":"/x.jpg"}},
          {"type":"snapshot","version":"x"},
          {"title":"Snap","type":"snapshot","version":"24w01a"}]}"#).unwrap();
        let n = parse_news(&v, 4);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0], News { title: "Minecraft 1.21.1".into(), version: "1.21.1".into(), kind: "release".into(), date: Some("2024-08-08T00:00:00Z".into()) });
        assert_eq!(n[1].date, None);
        assert!(parse_news(&serde_json::json!({}), 4).is_empty());
        assert_eq!(parse_news(&v, 1).len(), 1);
    }
}
