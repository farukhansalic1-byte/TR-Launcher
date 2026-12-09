import { log } from "./settings";
import { isDesktop } from "./backend";

const MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

export interface McVersion { id: string; type: "release" | "snapshot" | "old_beta" | "old_alpha"; releaseTime: string; url: string }
export interface Manifest { latest: { release: string; snapshot: string }; versions: McVersion[] }

let cache: Promise<Manifest> | null = null;
export function loadManifest(): Promise<Manifest> {
  if (!cache) {
    log("i", `Mojang sürüm listesi isteniyor: ${MANIFEST}`);
    const load: Promise<Manifest> = isDesktop
      ? import("./tauri").then((t) => t.getManifest())
      : fetch(MANIFEST).then((r) => {
          if (!r.ok) throw new Error(`Mojang ${r.status}`);
          return r.json() as Promise<Manifest>;
        });
    cache = load.catch((e) => { cache = null; throw e; });
  }
  return cache;
}
