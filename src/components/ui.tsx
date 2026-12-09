import type { ReactNode } from "react";
import { DESKTOP_ONLY_REASON } from "../lib/backend";

export function Icon({ d, size = 22 }: { d: string; size?: number }) {
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} /></svg>;
}

// TürkiyeCraft işareti: ay-yıldız, kırmızı zemin üzerinde beyaz.
export function Logo({ size = 44 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 48 48" role="img" aria-label="TürkiyeCraft">
      <rect width="48" height="48" rx="11" fill="#e03131" />
      <path d="M28 10.5A13.5 13.5 0 1 0 28 37.5 10.8 10.8 0 1 1 28 10.5z" fill="#fff" />
      <path d="M33 20l1.7 3.6 3.9.5-2.9 2.7.8 3.9-3.5-2-3.5 2 .8-3.9-2.9-2.7 3.9-.5z" fill="#fff" />
    </svg>
  );
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return <div className="empty"><strong>{title}</strong>{children}</div>;
}

export function DesktopNote() {
  return <div className="note">{DESKTOP_ONLY_REASON}</div>;
}

export function PageHead({ title, desc, right }: { title: string; desc?: string; right?: ReactNode }) {
  return (
    <div className="row" style={{ marginBottom: 20, alignItems: "flex-end" }}>
      <div style={{ flex: 1 }}><h1>{title}</h1>{desc && <p className="muted" style={{ marginTop: 6 }}>{desc}</p>}</div>
      {right}
    </div>
  );
}

export function fmtNum(n: number) {
  return n >= 1e6 ? `${(n / 1e6).toFixed(1)} Mn` : n >= 1e3 ? `${(n / 1e3).toFixed(1)} B` : String(n);
}
