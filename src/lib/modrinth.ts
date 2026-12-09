import { log } from "./settings";
import { isDesktop } from "./backend";

const BASE = "https://api.modrinth.com/v2";

export interface ModHit {
  project_id: string; slug: string; title: string; description: string;
  icon_url: string | null; downloads: number; author: string;
  categories: string[]; versions: string[]; project_type: string;
}
export interface SearchResult { hits: ModHit[]; total_hits: number }

export interface SearchOpts { query: string; type: string; loader?: string; mcVersion?: string; category?: string; sort: string; offset: number }

export async function searchModrinth(o: SearchOpts, signal?: AbortSignal): Promise<SearchResult> {
  // Masaüstünde arama Rust tarafından yapılır (kimlikli User-Agent, CSP/CORS'a bağımlı değil).
  if (isDesktop) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<SearchResult>("mod_search", { args: { query: o.query, kind: o.type, loader: o.loader || null, mc: o.mcVersion || null, category: o.category || null, sort: o.sort, offset: o.offset } });
  }
  const facets: string[][] = [[`project_type:${o.type}`]];
  if (o.loader && o.type === "mod") facets.push([`categories:${o.loader.toLowerCase()}`]);
  if (o.mcVersion) facets.push([`versions:${o.mcVersion}`]);
  if (o.category) facets.push([`categories:${o.category}`]);
  const q = new URLSearchParams({ query: o.query, facets: JSON.stringify(facets), index: o.sort, limit: "20", offset: String(o.offset) });
  const url = `${BASE}/search?${q}`;
  log("i", `Modrinth: ${url}`);
  const res = await fetch(url, { signal });
  if (!res.ok) throw new Error(`Modrinth ${res.status}`);
  return res.json();
}
