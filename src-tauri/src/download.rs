//! Güvenli indirme: .part dosyasına yaz, sha1 doğrula, sonra yeniden adlandır. Yeniden dener, eşzamanlılığı sınırlar.
use crate::error::{msg, Error, Result};
use futures_util::{stream, StreamExt};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone)]
pub struct Job { pub url: String, pub dest: PathBuf, pub sha1: Option<String>, pub size: Option<u64> }

#[derive(Default)]
pub struct Progress { pub done: AtomicU64, pub total: AtomicU64, pub cancelled: AtomicBool }

impl Progress {
    pub fn cancel(&self) { self.cancelled.store(true, Ordering::Relaxed); }
    pub fn is_cancelled(&self) -> bool { self.cancelled.load(Ordering::Relaxed) }
}

pub const CANCELLED: &str = "İptal edildi.";

pub async fn sha1_file(path: &Path) -> Result<String> {
    let data = tokio::fs::read(path).await?;
    Ok(hex::encode(Sha1::digest(&data)))
}

async fn already_ok(job: &Job) -> bool {
    let Ok(meta) = tokio::fs::metadata(&job.dest).await else { return false };
    if let Some(s) = job.size { if meta.len() != s { return false; } }
    match &job.sha1 { Some(h) => sha1_file(&job.dest).await.map(|x| x.eq_ignore_ascii_case(h)).unwrap_or(false), None => job.size.is_some() }
}

async fn try_once(client: &reqwest::Client, job: &Job, p: &Progress) -> Result<()> {
    let part = job.dest.with_extension(format!("{}part", job.dest.extension().map(|e| format!("{}.", e.to_string_lossy())).unwrap_or_default()));
    if let Some(dir) = job.dest.parent() { tokio::fs::create_dir_all(dir).await?; }
    let resp = client.get(&job.url).send().await?.error_for_status()?;
    let mut file = tokio::fs::File::create(&part).await?;
    let mut hasher = Sha1::new();
    let mut written = 0u64;
    let mut body = resp.bytes_stream();
    while let Some(chunk) = body.next().await {
        if p.is_cancelled() { drop(file); let _ = tokio::fs::remove_file(&part).await; p.done.fetch_sub(written, Ordering::Relaxed); return msg(CANCELLED); }
        let chunk = chunk?;
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
        p.done.fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    file.flush().await?;
    drop(file);
    let bad = |m: String| { let part = part.clone(); async move { let _ = tokio::fs::remove_file(&part).await; msg::<()>(m) } };
    if let Some(s) = job.size { if s != written { p.done.fetch_sub(written, Ordering::Relaxed); return bad(format!("Boyut uyuşmuyor ({}): beklenen {s}, gelen {written}", job.url)).await; } }
    if let Some(h) = &job.sha1 {
        let got = hex::encode(hasher.finalize());
        if !got.eq_ignore_ascii_case(h) { p.done.fetch_sub(written, Ordering::Relaxed); return bad(format!("SHA1 uyuşmuyor ({})", job.url)).await; }
    }
    tokio::fs::rename(&part, &job.dest).await?;
    Ok(())
}

pub async fn fetch_file(client: &reqwest::Client, job: &Job, p: &Progress) -> Result<()> {
    if p.is_cancelled() { return msg(CANCELLED); }
    if already_ok(job).await {
        p.done.fetch_add(job.size.unwrap_or(0), Ordering::Relaxed);
        return Ok(());
    }
    let mut last = Error::Msg("bilinmeyen hata".into());
    for attempt in 0..3u32 {
        match try_once(client, job, p).await {
            Ok(()) => return Ok(()),
            Err(e) => { if p.is_cancelled() { return Err(e); } last = e; tokio::time::sleep(std::time::Duration::from_millis(300 * 2u64.pow(attempt))).await; }
        }
    }
    Err(last)
}

pub async fn fetch_all(client: &reqwest::Client, jobs: Vec<Job>, concurrency: usize, p: &Progress) -> Result<()> {
    let results: Vec<Result<()>> = stream::iter(jobs).map(|j| async move { fetch_file(client, &j, p).await }).buffer_unordered(concurrency).collect().await;
    results.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn serve(body: &'static [u8]) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = s.read(&mut buf).await;
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(body).await;
                });
            }
        });
        format!("http://{addr}/f.bin")
    }

    fn tmp(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("trl-{}-{}", name, uuid::Uuid::new_v4())); d.join("a/f.bin") }

    #[tokio::test]
    async fn downloads_and_verifies() {
        let url = serve(b"merhaba").await;
        let sha = hex::encode(Sha1::digest(b"merhaba"));
        let dest = tmp("ok");
        let p = Progress::default();
        fetch_file(&reqwest::Client::new(), &Job { url, dest: dest.clone(), sha1: Some(sha), size: Some(7) }, &p).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"merhaba");
        assert_eq!(p.done.load(Ordering::Relaxed), 7);
        assert!(!dest.with_extension("bin.part").exists());
    }

    #[tokio::test]
    async fn rejects_wrong_sha1_and_leaves_no_file() {
        let url = serve(b"merhaba").await;
        let dest = tmp("bad");
        let r = fetch_file(&reqwest::Client::new(), &Job { url, dest: dest.clone(), sha1: Some("0".repeat(40)), size: Some(7) }, &Progress::default()).await;
        assert!(r.is_err());
        assert!(!dest.exists());
    }

    #[tokio::test]
    async fn cancel_stops_download_and_leaves_no_file() {
        let url = serve(b"merhaba").await;
        let dest = tmp("cancel");
        let p = Progress::default(); p.cancel();
        let e = fetch_file(&reqwest::Client::new(), &Job { url, dest: dest.clone(), sha1: None, size: Some(7) }, &p).await.unwrap_err();
        assert_eq!(e.to_string(), CANCELLED);
        assert!(!dest.exists());
    }

    #[tokio::test]
    async fn skips_valid_existing_file() {
        let dest = tmp("skip");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(&dest, b"merhaba").unwrap();
        let sha = hex::encode(Sha1::digest(b"merhaba"));
        let p = Progress::default();
        // erişilemeyen adres: indirme denenirse test başarısız olur
        fetch_file(&reqwest::Client::new(), &Job { url: "http://127.0.0.1:9/x".into(), dest, sha1: Some(sha), size: Some(7) }, &p).await.unwrap();
        assert_eq!(p.done.load(Ordering::Relaxed), 7);
    }
}
