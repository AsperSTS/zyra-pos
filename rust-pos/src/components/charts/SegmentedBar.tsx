import type { ReactNode } from "react";
import { cn } from "../ui";

export type Segment = {
  key: string;
  name: string;
  value: number;
  /** Cifra del renglón ("$1,250.00"). */
  figure: string;
  detail?: ReactNode;
};

/** Colores categóricos en orden fijo (validados): el color sigue a la entidad, no a su lugar. */
const SLOTS = ["bg-viz-c1", "bg-viz-c2", "bg-viz-c3", "bg-viz-c4", "bg-viz-c5", "bg-viz-c6"] as const;

/**
 * Un total repartido en partes: barra delgada segmentada sobre la lista que da nombre, cifra y
 * porcentaje de cada parte. `order` fija qué color le toca a cada clave; lo que no esté ahí
 * usa los colores que sobran y, pasado el sexto, se junta en «Otros».
 */
export function SegmentedBar({ segments, order, empty }: { segments: Segment[]; order: string[]; empty: string }) {
  const total = segments.reduce((sum, s) => sum + Math.max(0, s.value), 0);
  if (segments.length === 0 || total === 0) return <p className="py-6 text-center text-xs text-muted">{empty}</p>;

  const rank = (key: string) => (order.includes(key) ? order.indexOf(key) : order.length);
  const sorted = [...segments].sort((a, b) => rank(a.key) - rank(b.key) || b.value - a.value);
  const head = sorted.slice(0, sorted.length > SLOTS.length ? SLOTS.length - 1 : SLOTS.length);
  const tail = sorted.slice(head.length);
  const parts = tail.length
    ? [...head, { key: "otros", name: "Otros", value: tail.reduce((sum, s) => sum + s.value, 0), figure: "" }]
    : head;
  const share = (value: number) => Math.round((value / total) * 100);

  return (
    <div className="space-y-3">
      <div
        className="flex h-2 gap-0.5 overflow-hidden rounded-full"
        role="img"
        aria-label={parts.map((p) => `${p.name} ${share(p.value)}%`).join(", ")}
      >
        {parts.map((p, i) => (p.value > 0 ? <span key={p.key} className={cn("h-full", SLOTS[i])} style={{ flexGrow: p.value, flexBasis: 0 }} /> : null))}
      </div>
      <ul className="space-y-2">
        {parts.map((p, i) => (
          <li key={p.key} className="flex items-baseline gap-2 text-[13px]">
            <span className={cn("h-2.5 w-2.5 shrink-0 translate-y-px rounded-[3px]", SLOTS[i])} aria-hidden="true" />
            <span className="min-w-0 flex-1 truncate">
              {p.name}
              {p.detail && <span className="ml-2 text-[11px] text-muted">{p.detail}</span>}
            </span>
            {p.figure && <span className="shrink-0 font-semibold tabular-nums">{p.figure}</span>}
            <span className="w-9 shrink-0 text-right text-[11px] tabular-nums text-muted">{share(p.value)}%</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
