# PROJECT_STATUS

Güncelleme: 2026-12-08 · Aşama 5: Windows gerçek teste hazırlık. Microsoft girişine **geçilmedi**.

> **Önemli:** Bu ortamda GitHub Actions çalıştırılmadı, Windows'ta hiçbir şey çalıştırılmadı, Mojang/Modrinth/Forge/NeoForge/Fabric/Quilt sunucularına erişim yok. Aşağıdaki her "doğrulandı" ifadesi hangi yöntemle doğrulandığını belirtir.

## 1. Bu aşamada yapılanlar

| # | İstek | Sonuç |
|---|-------|-------|
| 1 | Windows iş akışı kontrolü | Baştan yazıldı: `permissions`, `Cargo`/`npm` önbelleği, Windows işi artık Linux testlerini beklemiyor, gereksiz "Tauri var mı?" koruması kaldırıldı, hedef `x86_64-pc-windows-msvc` açık, artifact yolu yalnızca `*.exe`, dosya yoksa iş **hata verir**. **`actionlint 1.7.12`: sorun yok.** **Çalıştırılmadı.** |
| 2 | NSIS paketi | `tauri.conf.json` Tauri CLI'nin kendi şemasına karşı doğrulandı: **0 hata**. NSIS paketi **üretilmedi** (yalnızca Windows'ta üretilir; bu ortamda MSVC/NSIS yok). |
| 3 | Eksik bağımlılık/derleme hatası | Rust crate'i `x86_64-pc-windows-gnu` hedefinde (testler dahil) derleme denemesi: bkz. §4. Gönderilecek hedef `msvc`; onu yalnızca GitHub Actions derleyebilir. |
| 4 | Mojang sabitlerinin doğrulanması | §2 tablosu. Hafızadan yazdıklarımı bağımsız açık kaynak kodla karşılaştırdım. |
| 5 | Modrinth `version_id` bağımlılığı | **Giderildi.** Yalnızca `version_id` ile tanımlı zorunlu bağımlılık artık kuruluyor; sürüm Minecraft sürümü + yükleyiciyle uyumluysa sabitlenen sürüm, değilse projenin en yeni uyumlu sürümü seçiliyor; çözülemezse açık hata. 3 yeni test. |
| 6 | Java indirme kartı | Rust olay biçimi sözleşme testiyle kilitlendi; kart, **taklit edilmiş Tauri arka ucu** ve bu biçimdeki olaylarla masaüstü modunda denendi (yüzde, MB, hız, durum, hata, İptal, durum çubuğu, Ayarlar'da Java listesi). Gerçek indirmeyle **denenmedi**. Bulunan iki kozmetik hata düzeltildi. |
| 7 | Windows uyumluluk incelemesi | §3. Gerçek bir hata bulunup düzeltildi (oyun çıktısı okuma). |

### Ek olarak bulunup düzeltilenler
- **Haberler masaüstünde çalışmayacaktı:** WebView'daki istek CSP tarafından engellenirdi. Artık Rust'tan çekiliyor (`get_news`).
- **Modrinth araması** tarayıcıdan gidiyordu; Modrinth tanımlayıcı User-Agent ister, tarayıcı bunu ayarlayamaz. Artık Rust'tan (`mod_search`) gidiyor ve `api.modrinth.com` CSP'den **çıkarıldı** (daha sıkı güvenlik). Girdiler doğrulanıyor (tür, sıralama, sürüm, kategori); HTTP 429 için Türkçe mesaj.
- **Mojang sürüm listesi:** `piston-meta` çökerse `launchermeta` yedeği denenir.
- **Forge sürümü:** önerilen sürüm (`promotions_slim.json`); alınamazsa `maven-metadata.xml`'den en yeni sürüm.
- **Windows'ta konsol penceresi parlaması:** `java -version` ve Forge/NeoForge yükleyicisi artık `CREATE_NO_WINDOW` ile çalışır.
- **Oyun çıktısı okuma (Windows'ta takılma riski):** satırlar UTF-8 varsayılarak okunuyordu; Türkçe Windows'ta UTF-8 olmayan bir bayt okumayı sessizce durdurur, boru dolar, oyun kilitlenebilirdi. Bayt tabanlı kayıpsız okuyucuya geçildi; test eklendi.

## 2. Sabit değerler: neyle doğrulandı?
"Karşılaştırıldı" = bağımsız bir açık kaynak projenin kaynak kodundaki değerle birebir aynı. **Hiçbiri canlı sunucuyla doğrulanmadı.**

| Değer | Durum |
|-------|-------|
| Java runtime `all.json` adresi ve kimliği `2ec0cc96…2871` | Karşılaştırıldı: `minecraft-launcher-lib 8.0` (PyPI) `runtime.py` ile aynı |
| Platform anahtarları (`windows-x64`, `linux`, `mac-os`…) | Karşılaştırıldı: aynı kütüphane |
| Runtime manifest biçimi (`type`/`downloads.raw`/`executable`/`target`) | Karşılaştırıldı: aynı kütüphane |
| `launchermeta…/version_manifest_v2.json` | Karşılaştırıldı (aynı kütüphane); `piston-meta` ana adres, bu yedek |
| NeoForge sürüm API'si ve yükleyici adresi | Karşılaştırıldı: aynı kütüphane |
| Fabric/Quilt meta (`/v2`, `/v3`) | Karşılaştırıldı: aynı kütüphane; `/profile/json` Fabric `fabric-meta` README'sinde belgeli |
| Forge `promotions_slim.json` ve Maven adresi | Karşılaştırıldı: `itzg/mc-image-helper` varsayılanı |
| Forge `maven-metadata.xml`, yükleyici adresi | Karşılaştırıldı: `minecraft-launcher-lib` |
| Modrinth `/search`, `/project/{id}/version`, `/version/{id}` | Yalnızca Modrinth'in belgelenmiş API'si; kaynak koduyla karşılaştırılmadı |
| Mojang haber adresi `launchercontent…/javaPatchNotes.json` ve JSON alanları | **Doğrulanamadı** (hafızadan). Bozuksa ana ekranda hata kutusu görünür, başka bir şey etkilenmez |
| Yükleyici `.sha1` dosyaları (Forge/NeoForge Maven) | **Doğrulanamadı**; yoksa kurulum güvenlik için durur |
| NeoForge/Forge için yıl tabanlı yeni Minecraft sürümleri (ör. `26.x`) eşlemesi | **Doğrulanmadı.** Eşleme `1.<a>.<b>` varsayar; yeni numaralandırmada "sürüm yok" hatası verebilir |

CI'da `mojang-integration` işi gerçek Mojang metadata'sını sorgular; sabit yanlışsa **o iş kırmızı olur** ve hangi bileşenin eksik olduğunu gösterir.

## 3. Windows uyumluluk incelemesi (kod okuma + Windows hedefine derleme; Windows'ta çalıştırılmadı)
- **Vanilla:** `windows-x64` runtime, `bin\java.exe`, `;` sınıf yolu ayracı, `/`'li kütüphane yolları (Windows kabul eder), konsolsuz süreç. İncelendi, sorun bulunmadı.
- **Fabric/Quilt:** yalnızca JSON + Maven jar indirir, platforma özel kod yok.
- **Forge/NeoForge:** resmî yükleyici `java -jar … --installClient <klasör>`; Java, ilgili Minecraft sürümünün Mojang runtime'ıdır; `launcher_profiles.json` oluşturulur. **En riskli kısım** (yükleyici kendi indirmelerini ve işlemcilerini çalıştırır); gerçek test şart.
- **Riskler (test edilmedi):** (a) kullanıcı adında Türkçe/ASCII dışı karakter (ör. `C:\Users\Çağlar`) ile **Java 8** (≤1.16 sürümleri) natives yolları; (b) 260 karakteri aşan yollar (Windows uzun yol ayarı kapalıysa); (c) çok uzun sınıf yolu komut satırı (32 767 karakter sınırı), büyük Forge profillerinde; (d) antivirüsün indirilen `.jar`/`.exe` dosyalarını geçici kilitlemesi (indirme 3 kez yeniden denenir); (e) imzasız kurulum → SmartScreen uyarısı; (f) varsayılan veri klasörü `%APPDATA%` (Roaming): kurumsal gezici profillerde büyük veri sorun olabilir.

## 4. Testler
- `cargo test`: **49 geçti, 0 başarısız, 2 `#[ignore]`** (son çalıştırma: User-Agent değişikliğinden sonra, Linux; önceki 47 + 2 yeni User-Agent testi) (39 önceki testin tamamı korundu; +8 yeni: 3 `version_id`, 1 arama, 1 manifest yedeği, 1 haber, 1 olay sözleşmesi, 1 çıktı okuyucu; Forge testi yedek senaryoyla genişletildi). Linux'ta.
- `tsc -b`, `vite build`: başarılı. Tarayıcıda 9 sayfa JS hatasız; masaüstü modu (taklit arka uç) JS hatasız.
- `actionlint 1.7.12`: temiz. `tauri.conf.json` şeması: 0 hata.
- `cargo check --target x86_64-pc-windows-gnu --tests`: **hatasız** (kütüphane + test kodu, Windows'a özel `cfg` yolları dahil; 1 zararsız uyarı: kullanılmayan bir test yardımcı fonksiyonu). Bu bir **derleme denetimidir**, çalıştırma değildir; gönderilecek `msvc` hedefi ise yalnızca Actions'ta derlenir (bu ortamda MSVC için `lib.exe` yok).
- **`#[ignore]`'lu 2 test** (gerçek Mojang ağı) çalıştırılamadı.
- Windows'ta `cargo test`: **çalıştırılmadı** (iş akışında var).

## 5. Hâlâ yok / doğrulanmadı
- Gerçek Mojang/Modrinth/yükleyici indirmesi, gerçek oyun başlatma, NSIS paketi, GitHub Actions çalışması, Tauri penceresi: **hiçbiri denenmedi.**
- Microsoft girişi/lisans (demo modunda açılır), Bedrock, CurseForge, güncelleyici, kalıcı dosya günlüğü (günlükler şimdilik yalnızca Konsol sayfasında, uygulama kapanınca kaybolur), kod imzalama.
- Modrinth'ten yalnızca mod kurulur (kaynak paketi/shader yok). Hash'siz Maven kütüphaneleri doğrulanamaz.
- Modrinth User-Agent güncellendi: `TurkiyeCraft-Launcher/<sürüm> (https://github.com/farukhansalic1-byte/TR-Launcher)`. Başlıkta ASCII dışı karakter (`ü`) riski olduğu için `TurkiyeCraft` yazıldı; sürüm uygulamanın gerçek sürümünden gelir (şu an 0.1.0). Gerçek Modrinth sunucusu bu başlığı kabul ediyor mu: **denenmedi** (istemcinin başlığı ağa yazdığı yerel sunucuyla test edildi).
- Android: başlanmadı (mimari uygun).

## 6. WINDOWS TEST REHBERİ (senin uygulayacağın adımlar)

### A. Projeyi GitHub'a gönder
1. https://github.com adresinde **boş** bir depo oluştur (oluşturuldu: https://github.com/farukhansalic1-byte/TR-Launcher; README/lisans eklenmemiş olmalı).
2. `tr-launcher.zip` dosyasını bir klasöre çıkar. Bilgisayarında [Git for Windows](https://git-scm.com/download/win) kurulu olmalı.
3. Çıkardığın `tr-launcher` klasöründe PowerShell aç ve çalıştır (depo adresin zaten yazılı):
   ```
   git init
   git add .
   git commit -m "TR Launcher ilk surum"
   git branch -M main
   git remote add origin https://github.com/farukhansalic1-byte/TR-Launcher.git
   git push -u origin main
   ```
   (İstenirse GitHub'a giriş yap.) `node_modules` ve `target` klasörleri zaten `.gitignore`'da; `package-lock.json` ve `src-tauri/Cargo.lock` gönderilmeli.

### B. Windows derlemesini başlat
1. Depoda **Actions** sekmesine gir. (İlk seferde "I understand my workflows, enable them" çıkarsa onayla.)
2. Push, `build` iş akışını **kendiliğinden başlatır**. Elle başlatmak için: soldan **build** → **Run workflow** → `main` → **Run workflow**.
3. 4 iş görürsün: `frontend`, `rust-test`, `mojang-integration`, `windows`. İlk Windows derlemesi uzun sürebilir (onlarca dakika, önbellek yokken).
4. Kırmızı bir iş olursa ona tıkla, hatalı adımın günlüğünü kopyala (bkz. §H). **`mojang-integration` kırmızıysa** Mojang sabitlerinden biri yanlış demektir; `windows` işi yine de devam eder.

### C. Kurulum paketini indir
1. Biten çalıştırmaya (yeşil tik) tıkla, sayfanın altındaki **Artifacts** bölümünden `TurkiyeCraft-Launcher-windows-x64-setup` dosyasını indir.
2. İndirilen `.zip`'i çıkar; içindeki `.exe` kurulum dosyasıdır.

### D. Windows'a kur
1. `.exe`'ye çift tıkla. SmartScreen **"Windows bilgisayarınızı korudu"** derse: **Ek bilgi** → **Yine de çalıştır** (paket imzasız olduğu için normaldir).
2. Dil olarak Türkçe'yi seç, kurulumu bitir (yönetici izni gerekmez; kullanıcıya kurulur).
3. Windows 10'da WebView2 yoksa kurulum onu indirir (internet gerekir).
4. Uygulamayı Başlat menüsünden aç. Pencere, TürkiyeCraft temasıyla açılmalı.

### E. Java otomatik indirmesini dene
1. (İsteğe bağlı) Komut istemine `java -version` yaz: Java yüklü olmasa bile test geçerli olmalı. **Ayarlar'da Java yolunu boş bırak.**
2. **Sürümler** → `1.21.1` (veya listedeki güncel bir sürüm) → **İndir**. **İndirme** sayfasında yüzde/hız/durum görünmeli.
3. **Java** sayfası → ad `Test`, aynı sürüm, **Vanilla** → **Profil oluştur** → **Kur**.
4. **Oyna** sayfası → **OYNA**. **İndirme** sayfasında **"Java 21 çalışma zamanı"** (veya sürüme uygun olan) kartı görünmeli; bitince oyun açılmalı.
5. Kontrol: `%APPDATA%\TurkiyeCraftLauncher\runtime\` klasöründe `java-runtime-…` klasörü ve içinde `bin\java.exe` olmalı. **Ayarlar** sayfasında "Java 21 · …" etiketi görünmeli.
6. Oyunu kapatıp tekrar **OYNA**: Java **yeniden indirilmemeli**.
7. İndirme sırasında **İptal**'i bir kez dene: kart "İptal edildi" göstermeli; yeniden denediğinde kaldığı yerden hızlı ilerlemeli.

### F. Vanilla Minecraft'ı başlat
1. Hesap eklenmediği için oyun **Demo modunda** açılır (beklenen). Oyun penceresi açılmalı.
2. **Konsol** sayfasında "Başlatılıyor: …" ve oyun çıktısı satırları akmalı. (Erişim jetonu yok; demo.)
3. Oyun kapanınca Konsol'da "Oyun kapandı (çıkış kodu: 0)" görünmeli.

### G. Fabric ve mod kurulumunu dene
1. **Java** → yeni profil: aynı sürüm + **Fabric** → **Profil oluştur** → **Kur** (İndirme sayfasında "Fabric · Minecraft …"). Profili **Seç**.
2. **Modlar** → "Hedef profil" olarak Fabric profilini seç → arama kutusuna `Fabric API` yaz → **Yükle**. "Kuruldu: …" yazısı çıkmalı; "Yüklü modlar" listesinde görünmeli.
3. `%APPDATA%\TurkiyeCraftLauncher\instances\<profil-kimliği>\mods\` içinde `.jar` dosyası olmalı.
4. **Oyna** → OYNA. Konsol'da Fabric yükleme satırları görünmeli, oyunda ana menüde "Fabric API" modu listelenmeli.
5. **Güncellemeleri denetle**, ardından **Kaldır**'ı dene (dosya silinmeli).
6. İstersen **Quilt**, **Forge**, **NeoForge** profillerini de dene (Forge/NeoForge'un kurulumu uzun sürebilir; bunlar en riskli kısımdır).

### H. Hataları kaydet
Her hata için şunları not al / gönder:
- Windows sürümü (Win 10/11), kullanıcı adında Türkçe karakter var mı?
- Hangi adımda, ne beklediğin, ne olduğu.
- **Konsol** sayfasında **Kopyala** → metni yapıştır.
- **İndirme** sayfasındaki kırmızı hata kutusunun metni.
- Oyun kendi çöktüyse: `%APPDATA%\TurkiyeCraftLauncher\instances\<profil>\logs\latest.log` ve varsa `crash-reports\` içindeki en yeni dosya.
- Derleme hatasıysa: Actions'taki kırmızı adımın günlüğü (veya çalıştırmanın bağlantısı).
- Ekran görüntüsü.

### I. Sonuç tablosu (doldur)
| Test | Beklenen | Sonuç |
|------|----------|-------|
| Actions: 4 iş yeşil | frontend, rust-test, windows yeşil (mojang-integration bilgi amaçlı) | |
| Kurulum paketi iniyor/kuruluyor | `.exe` açılıyor | |
| Uygulama açılıyor, tema doğru | Siyah/kırmızı arayüz | |
| Vanilla indirme + yüzde/hız | Tamamlandı | |
| Java otomatik indirme + tekrar indirmeme | `runtime\` klasörü, 2. açılışta indirme yok | |
| Vanilla başlatma (demo) | Oyun açılıyor | |
| Konsol çıktısı | Satırlar akıyor | |
| Fabric kurulum + Fabric API | Mod listede, oyunda yüklü | |
| Mod kaldırma/güncelleme denetimi | Çalışıyor | |
| Forge / NeoForge (isteğe bağlı) | Kurulum + başlatma | |

## 7. Sıradaki adım
Rehberi uygula, §I tablosunu ve hata notlarını gönder. Önce bulunan hatalar düzeltilecek; ardından (Windows testi geçince) Microsoft girişi, kalıcı günlükler ve güncelleyici.
