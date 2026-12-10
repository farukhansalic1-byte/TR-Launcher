# TürkiyeCraft Launcher – Android

> **Durum (dürüst özet):** Arayüz telefona uyarlandı ve test edildi. **Android'de Minecraft: Java Edition başlatma modülü YOK.**
> Bu ortamda Android SDK/NDK ve cihaz bulunmadığından **APK ve AAB üretilmedi** ve Android'de hiçbir şey çalıştırılmadı.

## Neden Windows dosyaları Android'de çalışmaz?
Minecraft: Java Edition'ın PC sürümü Windows/Linux/macOS için **masaüstü Java (HotSpot) + LWJGL + masaüstü OpenGL** ister.
Android'de bunların hiçbiri yoktur: farklı işletim sistemi (Bionic libc), farklı CPU ABI'leri (arm64-v8a), OpenGL ES, farklı Java çalışma zamanı.
Bu yüzden Windows'taki Mojang Java çalışma zamanı ve `.exe`/`.dll` dosyaları kullanılamaz (`platform_key()` Android'de bilerek `None` döner).

## Araştırma: Android'de Java Edition çalıştıran açık kaynak çözümler
GitHub'daki `LICENSE` dosyaları doğrudan okunarak doğrulandı:

| Proje | Lisans | Not |
|-------|--------|-----|
| PojavLauncher (`PojavLauncherTeam/PojavLauncher`) | **GPL-3.0** | Android'de OpenJDK + LWJGL3 uyarlaması + GL4ES; README'si eski (v2) sürümleri anlatıyor, güncel uyumluluk ayrıca denenmeli |
| ZalithLauncher (`ZalithLauncher/ZalithLauncher`) | **GPL-3.0** | Pojav tabanlı; eklenti tabanlı çoklu render desteği; OpenJDK (GPLv2+CE), LWJGL3 (BSD-3), GL4ES (MIT) kullanır |
| FoldCraftLauncher (`FCL-Team/FoldCraftLauncher`) | **GPL-3.0** | Pojav kökenli |

### Lisans sonuçları
- Bu projelerin **kodunu/başlatma modülünü** TR Launcher Android uygulamasına gömmek, birleşik eseri **GPL-3.0** altına sokar: uygulamanın tam kaynak kodu GPL-3.0 ile paylaşılmalıdır. TR Launcher'ın kaynak kodu açık ve GPL uyumluysa sorun yoktur; kapalı kaynak/ticari dağıtım **mümkün olmaz**.
- Mojang/Microsoft koşulları (Minecraft EULA ve Kullanım Yönergeleri) ayrıca geçerlidir. Bunları güncel metinlerinden okuyup hukuki olarak değerlendirmen gerekir; bu ortamdan minecraft.net'e erişemediğim için güncel koşulları **doğrulayamadım**. Bu projedeki yaklaşım: oyun dosyaları Mojang sunucularından indirilir, yeniden dağıtılmaz; oyun yalnızca **lisanslı** Microsoft hesabıyla başlatılır, lisans/giriş atlatılmaz, demo otomatik açılmaz.

## Gerçek bir Android başlatma modülü için gerekenler (yapılmadı)
1. Android için derlenmiş OpenJDK (arm64) çalışma zamanı ve JNI ile JVM başlatma.
2. LWJGL3'ün Android uyarlaması + OpenGL (GL4ES/ANGLE/MobileGlues gibi) çeviri katmanı.
3. Dokunmatik girdi → klavye/fare eşlemesi, ses, tam ekran/ekran yönü yönetimi.
4. Mojang sürüm JSON'unu Android'e uyarlayan başlatma satırı (Rust `launch.rs` mantığı paylaşılabilir; Java yolu/GL ayarları farklı).
5. Android Keystore ile güvenli hesap deposu (şu an Android'de yok: giriş jetonu saklanamaz, UI bunu açıkça söyler).
6. Çok sayıda cihazda (Adreno/Mali, 4-8 GB RAM) performans ve uyumluluk testi.
Bu, haftalarca süren ve gerçek cihaz gerektiren bir mühendislik işidir; sahte bir düğmeyle taklit edilmemiştir.

## Şu an Android uygulamasında olanlar / olmayanlar
- ✅ (tarayıcıda telefon boyutunda test edildi) Dikey düzen, alt menü, dokunmatik hedefler, tüm sayfalar.
- ✅ Ortak Rust çekirdeği (sürüm listesi, indirme, Modrinth, Microsoft giriş akışı) Android'e derlenebilir olacak şekilde yazıldı, **ama Android için derlenmedi/çalıştırılmadı**.
- ❌ OYNA: Android'de pasif; nedeni ekranda yazıyor.
- ❌ Android'de hesap oturumunun güvenli saklanması (Keystore) yok → giriş tamamlanamaz.
- ❌ Android veri klasörü: kod `app_data_dir()` kullanacak şekilde yazıldı, denenmedi.

## APK / AAB nasıl üretilir
**Yol 1 – GitHub Actions (önerilen):** depoya gönder → Actions → `android` → *Run workflow*. Çıktılar: `3-android-apk`, `4-android-aab`, `5-android-studio-projesi`. (İş akışı henüz çalıştırılmadı.)

**Yol 2 – Kendi bilgisayarında:** Android Studio (SDK + NDK), JDK 17, Rust, Node 22 kur; sonra:
```
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
npm ci
npx tauri android init          # src-tauri/gen/android = Android Studio projesi
npx tauri android build --apk --debug
npx tauri android build --aab
```
Android Studio'da `src-tauri/gen/android` klasörünü aç.

## Yayın imzası (AAB / Play Store)
```
keytool -genkey -v -keystore tr-launcher.jks -keyalg RSA -keysize 2048 -validity 10000 -alias trl
```
Anahtarı ve parolayı **asla depoya koyma**. İmzalama yapılandırması `src-tauri/gen/android/app/build.gradle.kts` içinde `signingConfigs` ile eklenir; bu adım yapılmadı.

## APK'yı telefona kurma
Hata ayıklama APK'sını telefona aktar → "Bilinmeyen kaynaklardan yükleme"ye izin ver → APK'ya dokun. (Henüz üretilmediği için denenmedi.)
