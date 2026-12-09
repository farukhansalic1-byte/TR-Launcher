import { useSyncExternalStore } from "react";

type Listener = () => void;

export function createStore<T>(key: string | null, initial: T) {
  let state: T = initial;
  if (key) {
    try {
      const raw = localStorage.getItem(key);
      if (raw) state = { ...(initial as object), ...JSON.parse(raw) } as T;
    } catch { /* bozuk kayıt: varsayılana dön */ }
  }
  const listeners = new Set<Listener>();
  return {
    get: () => state,
    set(next: T | ((s: T) => T)) {
      state = typeof next === "function" ? (next as (s: T) => T)(state) : next;
      if (key) { try { localStorage.setItem(key, JSON.stringify(state)); } catch { /* depolama dolu/kapalı */ } }
      listeners.forEach((l) => l());
    },
    subscribe(l: Listener) { listeners.add(l); return () => listeners.delete(l); },
  };
}

export function useStore<T>(s: ReturnType<typeof createStore<T>>): T {
  return useSyncExternalStore(s.subscribe, s.get);
}
