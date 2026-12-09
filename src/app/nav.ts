export type PageId = "home" | "java" | "bedrock" | "mods" | "versions" | "downloads" | "account" | "console" | "settings";
export const NAV: { id: PageId; label: string; title: string; icon: string }[] = [
  { id: "home", label: "Oyna", title: "Ana ekran", icon: "M3 11l9-8 9 8v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z" },
  { id: "java", label: "Java", title: "Java Edition", icon: "M4 6h16v10a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4zM8 2v2M12 2v2M16 2v2" },
  { id: "bedrock", label: "Bedrock", title: "Bedrock Edition", icon: "M12 2l9 5v10l-9 5-9-5V7zM12 12l9-5M12 12v10M12 12L3 7" },
  { id: "mods", label: "Modlar", title: "Mod Merkezi", icon: "M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5L18 18M6 18l2.5-2.5M15.5 8.5L18 6" },
  { id: "versions", label: "Sürümler", title: "Sürümler", icon: "M4 5h16M4 12h16M4 19h16" },
  { id: "downloads", label: "İndirme", title: "İndirme yöneticisi", icon: "M12 3v12m0 0l-4-4m4 4l4-4M4 20h16" },
  { id: "account", label: "Hesap", title: "Hesap ve skin", icon: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0" },
  { id: "console", label: "Konsol", title: "Konsol ve hata kayıtları", icon: "M4 6l6 6-6 6M12 19h8" },
  { id: "settings", label: "Ayarlar", title: "Ayarlar", icon: "M4 7h10M18 7h2M4 17h2M10 17h10M16 4v6M8 14v6" },
];
