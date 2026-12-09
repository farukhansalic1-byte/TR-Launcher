// Masaüstü (Tauri) ve tarayıcı modunu ayırır. Tarayıcıda yerel dosya/başlatma işlemleri yapılamaz.
export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const DESKTOP_ONLY_REASON =
  "Bu işlem yalnızca masaüstü uygulamasında çalışır (Rust arka ucu gerekir).";
