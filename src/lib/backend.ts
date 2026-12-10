// Tauri arka ucu var mı (masaüstü veya Android uygulaması)? Tarayıcıda yerel dosya/başlatma işlemleri yapılamaz.
export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Android WebView'unda mı çalışıyoruz? (Oyun başlatma modülü Android'de henüz yok.) */
export const isAndroid = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

export const DESKTOP_ONLY_REASON =
  "Bu işlem yalnızca uygulamada çalışır (Rust arka ucu gerekir).";

export const ANDROID_LAUNCH_REASON =
  "Android'de Minecraft: Java Edition başlatma modülü henüz yok. Sürüm, mod ve hesap yönetimi hazırlanıyor; oyunu şimdilik Windows sürümünden başlatabilirsin.";
