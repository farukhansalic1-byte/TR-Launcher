# PROJECT_STATUS

Güncelleme: 2026-12-10 · Aşama 6.1: "Temiz kurulum testi" düzeltmesi (üstüne Aşama 6: gerçek hesapla başlatma, telefon arayüzü, Windows ZIP/EXE).

> **Bu ortamda yapılamayanlar:** GitHub Actions çalıştırılmadı; Windows'ta, Android'de ve gerçek bir Minecraft penceresinde hiçbir şey çalıştırılmadı;
> Microsoft/Xbox/Mojang/Modrinth/Forge… sunucularına erişim yok; Android SDK/NDK yok. Bu yüzden **EXE, taşınabilir ZIP, APK ve AAB dosyaları üretilmedi** (boş/sahte dosya teslim edilmedi).
> Bunlar, kodu GitHub'a gönderince Actions'ın ürettiği "artifact"lardır (aşağıdaki tablo).

## 1. Teslimat durumu (5 çıktı)

| Çıktı | Durum | Nasıl elde edilir |
|-------|-------|-------------------|
| 1. Windows kurulum `.exe` | **ÜRETİLMEDİ** (bu ortamda yalnızca Windows'ta üretilir) | Actions → `build` → artifact **`1-windows-kurulum-exe`** |
| 2. Windows taşınabilir `.zip` | **ÜRETİLMEDİ** | Actions → `build` → artifact **`2-windows-tasinabilir-zip`** |
| 3. Android `.apk` | **ÜRETİLMEDİ** (Android SDK/NDK yok) | Actions → `android` → artifact **`3-android-apk`** |
| 4. Android `.aab` | **ÜRETİLMEDİ** | Actions → `android` → artifact **`4-android-aab`** (yayın imzası sizin anahtarınızla, bkz. `docs/ANDROID.md`) |
| 5. Kaynak kodlar + kurulum rehberi | **Teslim edildi** | `tr-launcher.zip` (kaynak), bu dosya, `docs/ANDROID.md`, `docs/WINDOWS_BUILD.md`, `docs/PORTABLE_OKUBENI.txt` |

Clean-install testi: **düzeltildi, yeniden yazıldı, henüz Actions'ta çalıştırılmadı** (bkz. §1b).

## 1b. "Temiz kurulum testi" hatası: neden ve düzeltme

**Hata:** `Kurulum sonrası uygulama exe dosyası bulunamadı` (yalnızca bu adım kırmızıydı).

**Kök neden — testin kendisi yanlıştı, kurulum değil.** Eski test uygulamayı `%LOCALAPPDATA%\Programs` altında arıyordu; bu yolu doğrulamadan varsaymıştım. Tauri'nin NSIS şablonunu (`tauri-cli-v2.13.0` etiketi, kullandığımız CLI ile aynı sürüm) GitHub'dan okuyarak gerçeği doğruladım:
- `currentUser` kurulumunun varsayılan dizini **`%LOCALAPPDATA%\<productName>`** = `%LOCALAPPDATA%\TürkiyeCraft Launcher` (`Programs` alt klasörü yok).
- `mainBinaryName` tanımlı olmadığından kurulan dosya ürün adı değil Cargo çıktısı **`tr-launcher.exe`**.
- Kayıt defterine `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<productName>` yazılır: `InstallLocation` (tırnaklı), `MainBinaryName`, `UninstallString`, `DisplayIcon`. Kaldırıcı: `uninstall.exe`.
- Kaldırıcı kullanıcı verisini **yalnızca** `/DELETEAPPDATA` bayrağıyla siler (`%APPDATA%\<identifier>`, `%LOCALAPPDATA%\<identifier>`); bayrak yoksa dokunmaz. Launcher'ın kendi verisi (`%APPDATA%\TurkiyeCraftLauncher`) bu kaldırıcının hiç silmediği bir klasördür.
- **İkinci, gizli hata:** NSIS kaldırıcısı kendini geçici klasöre kopyalayıp hemen dönebilir. Eski testteki `-Wait` + `Start-Sleep 3`, kaldırma bitmeden "veri korundu" diyebilirdi (yanlış başarı).

**Düzeltme (`scripts/ci/` + `build.yml`):**
- `install-discovery.ps1`: gerçek konumu **kayıt defterinden** (`InstallLocation`, `MainBinaryName`) okur; yoksa beklenen exe adıyla bilinen kök dizinlerde tarar; bulamazsa sessizce yol uydurmaz.
- `windows-installer-test.ps1`, üç adım: **1) Install** — temiz ortam denetimi, 3 konuma kullanıcı verisi işareti, `setup.exe /S`, çıkış kodu denetimi, gerçek dizin/exe adı/kaldırıcı tespiti ve yazdırılması; hatada ayrıntılı tanı çıktısı. **2) Launch** — kurulan exe'yi çalıştırır; **kendi kimliğini (`tr.turkiyecraft.launcher`) taşıyan bir `msedgewebview2` sürecinin 5 sn kesintisiz var olmasını bekler** (arayüz gerçekten ayağa kalktı; "süreç kapanmadı"dan güçlü kanıt). **3) Uninstall** — `uninstall.exe /S`; bitişi **sonuçtan** bekler (exe silindi + kayıt girdisi silindi, 120 sn zaman aşımı); sonra 3 veri konumunun durduğunu doğrular. `/DELETEAPPDATA` verilmez; yalnızca testin kendi işaret dosyaları silinir.
- `test-discovery.ps1`: keşif mantığının 11 kontrollük birim testi; iş akışında kurulumdan önce çalışır.
- Paketler (`1-windows-kurulum-exe`, `2-windows-tasinabilir-zip`) artık **testlerden önce** yüklenir; test kırmızı olsa da paketler indirilebilir.
- Dokunulmayanlar (eski teslimle karşılaştırıldı): `frontend`, `rust-test`, `mojang-integration` işleri ve Windows işinin ilk 10 adımı aynı; `android.yml` birebir aynı. Taşınabilir ZIP açılış testi duruyor (artık `if: always()`).

**Bu ortamda doğrulananlar:**
- Keşif mantığı, PowerShell 7.7 ile **11/11 geçti** (eski testin kaçırdığı gerçek yerleşim dahil: `Programs` yok, dizin adında boşluk + `ü`, tırnaklı `InstallLocation`).
- Üç betiğin sözdizimi hatasız. Install/Uninstall aşamaları Linux'ta **sahte yükleyiciyle uçtan uca kuru çalıştırıldı**: olumlu senaryo geçti; **üç bozuk senaryo doğru hata verdi** (yükleyici sıfırdan farklı kodla çıkıyor; yükleyici hiçbir şey kurmuyor — eski hatanın türü; kaldırıcı kullanıcı verisini siliyor).
- `actionlint 1.7.12`: `build.yml` ve `android.yml` temiz.
- **Gerçek uygulama başlatma (Linux, sanal ekran):** hata ayıklama sürümü derlendi; gerçek Tauri penceresi (1180×740) çökmeden 25 sn çalıştı; arayüz gerçek Rust arka ucuyla konuştu (masaüstü modu algılandı; Hesap sayfasındaki "Azure kimliği gir" durumu gerçek `auth_ready` komutundan geldi). Bu **Windows kanıtı değildir**.

**Doğrulanamayanlar (Actions'ta ilk çalışmada görülecek):** kayıt defteri okuma ve `Get-CimInstance` ile WebView2 süreci kontrolü (yalnızca Windows'ta çalışır), gerçek NSIS kurulumu/kaldırması, runner'da WebView2 bulunması. **Hiçbiri henüz çalıştırılmadı; testin geçeceğini garanti edemem.** WebView2 runner'da yoksa adım 2 kırmızı olur ve nedenini yazar. Beklenen: dizin `%LOCALAPPDATA%\TürkiyeCraft Launcher`, exe `tr-launcher.exe` (çıktıda yazdırılır; farklıysa kayıt defterindeki değer esas alınır).

## 2. Minecraft başlatma: "demo" sorunu düzeltildi

**Kök neden (koddan doğrulandı):** arayüz `launch_game`'e her zaman `account: null` gönderiyordu ve Rust hesap yoksa sessizce Mojang demo moduna düşüyordu. Gerçek bir Microsoft girişi hiç yoktu.

**Yapılan:**
- `src-tauri/src/auth.rs` (yeni): Microsoft **cihaz kodu** akışı → Xbox Live → XSTS → Minecraft Services `login_with_xbox` → `minecraft/profile` ile **Java lisans kontrolü**. Resmî yöntem; lisans/giriş atlatılmaz.
- **Lisans yoksa** (profil 404): açık Türkçe mesaj, hesap kaydedilmez, oyun başlatılmaz. Hesap yoksa başlatma **reddedilir**; demo artık otomatik açılmaz.
- **Jeton güvenliği:** yenileme jetonu yalnızca işletim sisteminin güvenli deposunda (Windows Kimlik Bilgisi Yöneticisi, `keyring`); depo sınırını aşmasın diye parçalanarak yazılır. Erişim jetonu yalnızca bellekte. Diske, günlüğe ve arayüze jeton yazılmaz (arayüz yalnızca hesap UUID'si gönderir). Komut günlüğünde jeton maskelenir.
- Oturum otomatik yenilenir (jeton rotasyonu dahil); süresi dolduysa "yeniden giriş yap" der.
- Hata mesajları: Xbox profili yok, ülke kısıtı, yaş doğrulaması, çocuk hesabı, **Azure uygulaması Mojang onaylı değil (HTTP 403)**, kod süresi doldu/reddedildi, yanlış Azure ayarı.
- Arayüz: Hesap sayfası (kod gösterimi, tarayıcıda aç, kopyala, iptal, hesap listesi, skin yüzü, çıkış), OYNA hesap seçilmeden pasif ve nedeni yazıyor, üst çubukta hesap adı.
- Ayrıca: Windows'ta `java.exe`/yükleyici konsol penceresi açmaz; oyun çıktısı UTF-8 olmasa da okunur (önceki aşama).

**"Orijinal Minecraft ana menüsü açılıyor mu?"** — Başlatma, Mojang'ın resmî `client.jar`'ını gerçek erişim jetonuyla, resmî Java çalışma zamanıyla çalıştırır; yani açılan şey sahte/web ekran değil gerçek istemcidir. **Ancak bunu gerçek bir hesapla, gerçek bir Windows'ta henüz kimse denemedi.** Menüler (Tek/Çok Oyunculu, Realms, Seçenekler, Çık) Minecraft'ın kendi arayüzündedir; launcher onlara karışmaz.

### ZORUNLU: Microsoft girişi için SENİN yapman gerekenler
Bunlar yapılmadan giriş **çalışmaz** (uydurma kimlik kullanmadım; resmî Minecraft Launcher'ın kimliği de kullanılamaz):
1. **Azure'da uygulama kaydet:** portal.azure.com → *Microsoft Entra ID* → *Uygulama kayıtları* → *Yeni kayıt*. Desteklenen hesap türü: **"Yalnızca kişisel Microsoft hesapları"**. Kayıttan sonra *Kimlik doğrulama* → *Kamusal istemci akışlarına izin ver* = **Evet**.
2. **Uygulama (istemci) kimliğini** kopyala (36 karakterlik GUID).
3. **Mojang onayı:** https://aka.ms/mce-reviewappid adresindeki formla bu kimliği Mojang'a onaylat. Onaylanana kadar Minecraft hizmetleri **HTTP 403** verir (uygulama bunu açıkça söyler). Süre bende bilinmiyor.
4. Kimliği uygulamada **Hesap** sayfasına yapıştır. (İstersen GitHub deposunda *Settings → Secrets → Actions* içinde `TRL_MS_CLIENT_ID` adıyla ekle; derlenen uygulamaya varsayılan olarak gömülür.)

## 3. Mobil (Android) uyarlaması

**Yapılan ve test edilen (tarayıcıda 390×844, Android kullanıcı kimliği ile):**
- Aynı marka kimliği ve renkler; yatay yerleşim dikeye çevrildi: **alt menü** (Oyna, Java, Modlar, İndirme, Hesap) + **"Daha" paneli** (Bedrock, Sürümler, Konsol, Ayarlar), tek sütun kartlar, 44 px dokunma hedefleri, güvenli alan boşlukları.
- 9 sayfanın hepsinde yatay taşma yok; JS hatası yok. Masaüstü düzeni değişmedi (kenar çubuğu dikey, alt menü görünmez; doğrulandı).
- PC özellikleri ortak arayüz ve ortak Rust çekirdeği olarak mobilde de var (sürüm listesi, indirme, Modrinth, hesap akışı) — **Android'de derlenmedi/çalıştırılmadı**.

**Android'de Minecraft: Java Edition başlatma — YAPILMADI (dürüst gerekçe):**
- PC'nin Windows dosyaları Android'de çalışmaz; gerçek çözüm Android'e özel JVM + LWJGL + GL çevirisi gerektirir. Bu, aylarca/ cihaz testi isteyen bir iştir ve bu ortamda test edilemez.
- Araştırma (LICENSE dosyaları GitHub'dan okundu): **PojavLauncher, ZalithLauncher ve FoldCraftLauncher üçü de GPL-3.0.** Kodlarını gömmek TR Launcher Android uygulamasını **GPL-3.0** yapar (kaynak açık kalmak zorunda; kapalı/ticari dağıtım olmaz). Mojang EULA/yönergeleri ayrıca incelenmeli (bu ortamdan güncel metne erişemedim). Ayrıntı: `docs/ANDROID.md`.
- Bu yüzden Android'de OYNA **pasif** ve nedeni ekranda yazıyor; sahte düğme yok. Android'de güvenli hesap deposu (Keystore) da yok → giriş orada tamamlanamaz (arayüz bunu hata olarak gösterir).
- Android Studio projesi **bu ortamda üretilemedi** (`tauri android init` Android SDK ister). Üretmek için: Actions `android` iş akışı (artifact `5-android-studio-projesi`) veya `docs/ANDROID.md`'deki komutlar. Proje, Windows projesini bozmamak için `src-tauri/gen/android` altında **üretilir** (ayrı klasör, depoya zorunlu değil).

## 4. Windows teslimatı
- **Taşınabilir mod eklendi:** exe'nin yanında `portable.txt` varsa tüm veri (ayarlar, profiller, Java, oyun, modlar, WebView2 verisi) `data\` altında kalır; yoksa eski davranış (`%APPDATA%\TurkiyeCraftLauncher`). Mevcut kullanıcı verisine dokunulmaz (birim testli: yalnızca yol hesaplanır, hiçbir şey silinmez/taşınmaz).
- NSIS kaldırıcısı oyun/ayar klasörünü (`TurkiyeCraftLauncher`) silmez; (Tauri'nin "uygulama verisini sil" kutusu yalnızca `tr.turkiyecraft.launcher` klasörlerine dokunur.) Bu, Actions'taki temiz kurulum testiyle **doğrulanacak**, henüz doğrulanmadı.
- ZIP içeriği: `TurkiyeCraft Launcher.exe`, `portable.txt`, `OKUBENI.txt`. WebView2 çalışma zamanı **gömülü değil**: Windows 11'de hazır, Windows 10'da yoksa Microsoft'tan kurulmalı (OKUBENI'de yazıyor). Java'yı launcher kendisi indirir.
- 64-bit (x86_64) tek hedef. ARM64 Windows desteklenmiyor.

## 5. Testler (bu ortamda)
- `cargo test` (son çalıştırma; Rust kodu bu turda DEĞİŞMEDİ): **61 geçti, 0 başarısız, 2 `#[ignore]`** (gerçek Mojang ağı gerektirenler). Önceki 49 testin tamamı korundu; +10 giriş (tam akış, lisans yok, XSTS hataları, Mojang onayı 403, reddedildi/süre doldu/iptal, yenileme + jeton rotasyonu, depo parçalama, jeton sızıntısı yok…), +1 "hesapsız başlatma reddedilir", +1 taşınabilir mod. (Linux)
- `cargo check --target x86_64-pc-windows-gnu --tests` (Windows kimlik deposu `keyring` dahil): **hatasız** (1 zararsız uyarı: kullanılmayan test yardımcısı); `keyring` Windows arka ucu derlendi. Bu bir **derleme denetimidir**, çalıştırma değildir; gönderilecek `msvc` hedefi yalnızca Actions'ta derlenir.
- `tsc -b`, `vite build`: başarılı. `actionlint 1.7.12`: `build.yml` ve `android.yml` temiz.
- Arayüz (taklit Tauri arka ucuyla): hesapsız OYNA pasif + neden; giriş butonu; cihaz kodu; hesap listesi + lisans etiketi; hesapla OYNA aktif; `launch_game` yalnızca `account_id` (jeton yok, `demo` yok) gönderir; lisans hatası kullanıcıya gösterilir. 7/7 geçti. Telefon düzeni 9 sayfada yatay taşmasız.
- **Gerçek sunucuyla test:** Microsoft/Xbox/Minecraft girişi, Mojang/Modrinth/yükleyiciler **denenmedi**; giriş zinciri yerel sahte sunucuyla uçtan uca ve hata yollarıyla (10 test) denendi. Gerçek Xbox/Minecraft servislerinin yanıt biçimi beklentimle birebir mi: **doğrulanmadı** (bilgi birikimim + proje yönergesi).

## 6. Hâlâ yok / bilinmeyen
- Gerçek Minecraft penceresi hiç açılmadı; Windows'ta hiçbir şey çalıştırılmadı; Actions hiç çalışmadı.
- Android: başlatma modülü, Keystore, APK/AAB, Android'de herhangi bir çalıştırma.
- Önceki aşamalardan: Bedrock, CurseForge, güncelleyici, kalıcı dosya günlüğü, kod imzalama; Modrinth'ten yalnızca mod; çoklu hesap seçimi basit; Forge/NeoForge'un yıl tabanlı yeni Minecraft sürümleri (26.x) eşlemesi doğrulanmadı.

## 7. WINDOWS TEST REHBERİ
**A. GitHub'a gönder** (depo: https://github.com/farukhansalic1-byte/TR-Launcher): zip'i çıkar → klasörde PowerShell:
```
git init
git add .
git commit -m "TR Launcher"
git branch -M main
git remote add origin https://github.com/farukhansalic1-byte/TR-Launcher.git
git push -u origin main
```
**B. Derle:** Depoda *Actions* → `build` (push ile kendiliğinden başlar; elle: *Run workflow*). İşler: `frontend`, `rust-test`, `mojang-integration` (bilgi amaçlı), `windows`. **Android için ayrıca:** *Actions → android → Run workflow*.
**C. İndir:** çalışmanın altındaki *Artifacts*: `1-windows-kurulum-exe` (kurulum), `2-windows-tasinabilir-zip` (ZIP).
**D. Kur:** `.exe` → SmartScreen: *Ek bilgi → Yine de çalıştır*. **Taşınabilir:** ZIP'i `D:\TurkiyeCraft` gibi bir klasöre çıkar, `TurkiyeCraft Launcher.exe`.
**E. Hesap:** §2'deki Azure/Mojang adımlarını tamamla → *Hesap* sayfasına kimliği yapıştır → *Microsoft ile giriş yap* → gösterilen kodu açılan Microsoft sayfasına gir. Hesap, "Java Edition lisanslı" etiketiyle görünmeli. Lisansı olmayan bir hesapla denersen açık bir uyarı görmelisin.
**F. Oyna:** *Sürümler* → bir sürüm *İndir*; *Java* → profil oluştur → *Kur*; *Oyna* → **OYNA**. İlk seferde Java otomatik iner (*İndirme* sayfası). Orijinal Minecraft ana menüsü açılmalı (Tek Oyunculu, Çok Oyunculu, Realms, Seçenekler). Başlık çubuğunda "Demo" yazmamalı.
**G. Fabric + mod:** Fabric profili oluştur/Kur → *Modlar* → hedef profil → "Fabric API" → *Yükle* → OYNA.
**H. Hata kaydı:** *Konsol* → *Kopyala*; *İndirme* hata kutusu; oyun çökerse `%APPDATA%\TurkiyeCraftLauncher\instances\<profil>\logs\latest.log`; Actions'ta kırmızı adımın günlüğü; ekran görüntüsü.
**I. Android:** `docs/ANDROID.md`.

| Test | Beklenen | Sonuç |
|------|----------|-------|
| Actions `windows` işi: testler + NSIS paketi | yeşil | |
| Temiz kurulum 1/3 (kurulum + gerçek konum) | çıktıda dizin ve `tr-launcher.exe` yazar | |
| Temiz kurulum 2/3 (uygulama açıldı, WebView2) | "Uygulama AÇILDI" yazar | |
| Temiz kurulum 3/3 (kaldırma, veri korundu) | "Kullanıcı verisi korundu" yazar | |
| Kurulum `.exe` / taşınabilir ZIP açılıyor | arayüz açılır | |
| Microsoft girişi (Azure + Mojang onayı sonrası) | hesap "Java Edition lisanslı" | |
| Lisanssız hesap | açık uyarı, oyun başlamaz | |
| OYNA → gerçek Minecraft ana menüsü | Demo değil, tam oyun | |
| Java otomatik indirme, 2. açılışta yeniden inmez | evet | |
| Fabric + Fabric API | yüklü | |
| Kaldırınca kullanıcı verisi duruyor | evet | |
| `android` iş akışı APK/AAB üretiyor | artifact var | |
