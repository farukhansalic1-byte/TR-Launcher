// Rust arka ucuna köprü. Yalnızca masaüstü uygulamasında çağrılır (isDesktop).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { downloads, log, settings } from "./settings";
import type { Manifest } from "./mojang";

const gd = () => settings.get().gameDir || null;

export interface SystemInfo { total_ram_mb: number; os: string; default_game_dir: string }
export const systemInfo = () => invoke<SystemInfo>("system_info");
export const getManifest = () => invoke<Manifest>("get_manifest", { gameDir: gd() });
export const listInstalled = () => invoke<string[]>("list_installed", { gameDir: gd() });
export const uninstallVersion = (id: string) => invoke<void>("uninstall_version", { id, gameDir: gd() });
export const installVersion = (id: string) => invoke<void>("install_version", { id, gameDir: gd() });
export const getNews = () => invoke<{ title: string; version: string; kind: string; date?: string | null }[]>("get_news");
export const cancelTask = (id: string) => invoke<boolean>("cancel_task", { id });
export interface RuntimeInfo { component: string; version: string; major: number | null }
export const listRuntimes = () => invoke<RuntimeInfo[]>("list_runtimes", { gameDir: gd() });
export const javaInfo = () => invoke<{ found: boolean; major: number | null }>("java_info", { path: settings.get().javaPath || null });

export function launchGame(id: string, ramMb: number, profileId: string) {
  const s = settings.get();
  return invoke<number>("launch_game", { id, opts: { java_path: s.javaPath || null, ram_mb: ramMb, jvm_args: s.jvmArgs || null, game_dir: s.gameDir || null, account: null, instance: profileId } });
}

export type LoaderKind = "Fabric" | "Quilt" | "Forge" | "NeoForge";
export const installLoader = (kind: LoaderKind, mc: string) => invoke<string>("install_loader", { kind, mc, javaPath: settings.get().javaPath || null, gameDir: gd() });

export interface LockEntry { project_id: string; slug: string; title: string; version_id: string; version_number: string; filename: string; sha1: string; source: string; dependency: boolean }
export interface UpdateInfo { project_id: string; title: string; current: string; latest: string }
export const modInstall = (profileId: string, projectId: string, mc: string, loader: string) => invoke<LockEntry[]>("mod_install", { profileId, projectId, mc, loader, gameDir: gd() });
export const modList = (profileId: string) => invoke<LockEntry[]>("mod_list", { profileId, gameDir: gd() });
export const modRemove = (profileId: string, projectId: string) => invoke<void>("mod_remove", { profileId, projectId, gameDir: gd() });
export const modCheckUpdates = (profileId: string, mc: string, loader: string) => invoke<UpdateInfo[]>("mod_check_updates", { profileId, mc, loader, gameDir: gd() });

export async function pickFolder(): Promise<string | null> {
  const r = await openDialog({ directory: true, multiple: false });
  return typeof r === "string" ? r : null;
}

let wired = false;
export async function wireEvents() {
  if (wired) return; wired = true;
  await listen<{ id: string; label: string; done: number; total: number; speed: number; state: "active" | "done" | "error" | "cancelled"; error?: string }>("dl-progress", (e) => {
    const p = e.payload;
    downloads.set((l) => [...l.filter((d) => d.id !== p.id), { id: p.id, label: p.label, done: p.done, total: p.total, speed: p.speed, state: p.state, error: p.error }]);
    if (p.state === "error") log("e", `${p.label}: ${p.error}`);
    if (p.state === "cancelled") log("w", `${p.label}: iptal edildi.`);
    if (p.state === "done") log("i", `${p.label} kuruldu.`);
  });
  await listen<{ line: string; level: "i" | "w" }>("game-log", (e) => log(e.payload.level, e.payload.line));
  await listen<number | null>("game-exit", (e) => log("i", `Oyun kapandı (çıkış kodu: ${e.payload ?? "bilinmiyor"}).`));
}
