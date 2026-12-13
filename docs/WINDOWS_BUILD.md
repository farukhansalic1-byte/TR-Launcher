# Windows derleme ortamı

> Adım adım test rehberi: `PROJECT_STATUS.md` → "WINDOWS TEST REHBERİ". Aşağısı arka plan bilgisidir.

Geliştirme ortamında Rust 1.100 (conda-forge) ve Tauri 2 ile Linux'ta derleme/test yapıldı. Windows paketi bu ortamda üretilemez; iki yoldan yapılır.

## A) GitHub Actions (önerilen)
1. Projeyi bir GitHub deposuna it.
2. `.github/workflows/build.yml` Windows işini `windows-latest` üzerinde çalıştırır (Rust stable, Node 22, WebView2 hazır).
3. Çıktı (NSIS `.exe` / `.msi`) "Artifacts" altında `tr-launcher-windows` adıyla iner.

## B) Kendi Windows 10/11 bilgisayarında
1. Node.js 22 LTS kur.
2. https://rustup.rs ile Rust'ı kur, ardından `rustup default stable`.
3. "Visual Studio Build Tools" kur, "C++ ile masaüstü geliştirme" iş yükünü seç.
4. WebView2 çalışma zamanı Windows 11'de hazırdır; Windows 10'da Microsoft'tan kur.
5. Proje klasöründe: `npm ci` sonra `npx tauri build`.

İmzalama: kod imzalama sertifikası olmadan Windows SmartScreen uyarısı çıkar. Güncelleme sistemi için ayrıca Tauri updater anahtarı üretilmelidir (henüz yapılmadı).

## Java
Kullanıcının Java kurması gerekmez: launcher, Mojang'ın Java çalışma zamanını `runtime/` klasörüne indirir. Gerçek ağ testi (kendi bilgisayarında): `cargo test real_mojang -- --ignored --nocapture` (`src-tauri` içinde).

## Android (ileride)
Şu an başlanmadı. Rust kütüphanesi `cdylib`/`staticlib` ve `mobile_entry_point` ile mobil girişe hazır; Mojang Java runtime Android'de yok, ayrı çözüm gerekecek.

## Windows gerçek test rehberi
Adım adım rehber (GitHub'a gönderme, Actions derlemesi, kurulum, Java/Vanilla/Fabric denemesi, hata kaydı) `PROJECT_STATUS.md` içinde, "WINDOWS TEST REHBERİ" bölümündedir.

## İş akışı (`.github/workflows/build.yml`)
`frontend` → `rust-test` (Linux) ve `mojang-integration` (gerçek Mojang metadata, bilgi amaçlı) → `windows` (cargo test + NSIS, `x86_64-pc-windows-msvc`). Windows işi yalnızca `frontend`'e bağlıdır; Linux testleri kırmızı olsa da kurulum paketi üretilir. Çıktı: `TurkiyeCraft-Launcher-windows-x64-setup` artifact'ı.

## Çıktı
GitHub Actions `windows` işi, `TurkiyeCraft-Launcher-windows-x64-setup` adıyla NSIS `.exe` kurulum paketini artifact olarak yükler (14 gün saklanır). Paket imzasızdır; SmartScreen uyarısı beklenir.

## Temiz kurulum testi (CI)
`scripts/ci/` altındaki betikler gerçek NSIS kurulumunu sessiz yapar, kurulum konumunu ve exe adını **kayıt defterinden** okur, uygulamayı açıp WebView2 arayüzünü doğrular, sessiz kaldırır ve kullanıcı verisinin korunduğunu denetler. Ayrıntı ve doğrulanamayanlar: `PROJECT_STATUS.md` §1b. Yerelde keşif testi: `pwsh scripts/ci/test-discovery.ps1`.
