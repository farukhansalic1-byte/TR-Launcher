import { createStore } from "./store";

export interface Settings {
  theme: "siyah" | "antrasit";
  ramMb: number;
  javaPath: string;
  jvmArgs: string;
  gameDir: string;
  curseforgeKey: string;
  /** Azure uygulama (istemci) kimliği: gizli değil, herkese açık bir kimliktir. */
  msClientId: string;
  /** Seçili Microsoft hesabı (UUID) ve görünen adı. Jeton burada ASLA tutulmaz. */
  account: string;
  accountName: string;
}

export const settings = createStore<Settings>("trl.settings", {
  theme: "siyah", ramMb: 4096, javaPath: "", jvmArgs: "", gameDir: "", curseforgeKey: "", msClientId: "", account: "", accountName: "",
});

export const LOADERS = ["Vanilla", "Fabric", "Forge", "NeoForge", "Quilt"] as const;
export type Loader = (typeof LOADERS)[number];

export interface Profile { id: string; name: string; mcVersion: string; loader: Loader; ramMb: number; lastPlayed?: number; versionId?: string }
export const profiles = createStore<{ list: Profile[]; selected: string | null }>("trl.profiles", { list: [], selected: null });

export type LogLevel = "i" | "w" | "e";
export interface LogLine { t: number; lvl: LogLevel; msg: string }
export const logs = createStore<LogLine[]>(null, []);
export function log(lvl: LogLevel, msg: string) {
  logs.set((l) => [...l.slice(-999), { t: Date.now(), lvl, msg }]);
}

export interface DownloadItem { id: string; label: string; done: number; total: number; speed: number; state: "active" | "done" | "error" | "cancelled"; error?: string }
export const downloads = createStore<DownloadItem[]>(null, []);
