import type { ReactNode } from "react";
import { usePhone } from "../../lib/usePhone";
import { cn } from "../ui";

/**
 * Qué dice el color de la barra (DESIGN.md, «Gráficas»):
 * - `main`: la magnitud que se compara, sin juicio (dinero vendido, ganancia).
 * - `soft`: lo mismo, pero en segundo plano frente a un renglón destacado.
 * - `good`: está bien o sube (verde). `bad`: pérdida o baja (rojo).
 * - `warn`: pide atención (amarillo): mercancía parada, por agotarse. Siempre con texto.
 * - `neutral`: referencia (lo demás, lo necesario).
 */
export type BarTone = "main" | "soft" | "good" | "bad" | "warn" | "neutral";

const TONE: Record<BarTone, string> = {
  main: "bg-viz-main",
  soft: "bg-viz-main-soft",
  good: "bg-viz-pos",
  bad: "bg-viz-neg",
  warn: "bg-viz-warn",
  neutral: "bg-muted/35",
};

export type RankedRow = {
  key: string;
  name: string;
  /** Lo que da el largo de la barra. */
  value: number;
  /** Cifra al final del renglón ("$1,250.00"). */
  figure: string;
  /** Detalle del renglón ("12 vendidos", "34%"). */
  detail?: ReactNode;
  /** Color de este renglón; si falta, el de la lista. */
  tone?: BarTone;
};

/**
 * Barras ordenadas sobre la misma línea base para comparar partes entre sí (productos,
 * categorías). Cada renglón lleva nombre, cifra y barra. En el teléfono el detalle va en su
 * propio renglón para no cortar el nombre ni el detalle.
 */
export function RankedBars({
  rows,
  empty,
  tone = "main",
  bars = true,
}: {
  rows: RankedRow[];
  empty: string;
  tone?: BarTone;
  /** `false`: solo la lista. Para cuando el largo no distingue nada (todos iguales). */
  bars?: boolean;
}) {
  const phone = usePhone();
  if (rows.length === 0) return <p className="py-4 text-center text-xs text-muted">{empty}</p>;
  const max = Math.max(1, ...rows.map((r) => r.value));
  // En escritorio un detalle corto va junto al nombre; uno largo, en su propio renglón.
  const below = (row: RankedRow) => phone || (typeof row.detail === "string" && row.detail.length > 18);
  return (
    <ol className={bars ? "space-y-2.5" : "divide-y divide-line-soft"}>
      {rows.map((row) => (
        <li key={row.key} className={bars ? undefined : "py-2 first:pt-0 last:pb-0"}>
          <div className="flex items-baseline justify-between gap-3 text-[13px]">
            <span className="min-w-0 truncate">
              {row.name}
              {row.detail && !below(row) && <span className="ml-2 text-xs text-muted">{row.detail}</span>}
            </span>
            <span className="shrink-0 font-semibold tabular-nums">{row.figure}</span>
          </div>
          {row.detail && below(row) && <div className="truncate text-xs text-muted">{row.detail}</div>}
          {bars && (
          <div className="mt-1 h-1.5 md:h-2">
            <div
              className={cn("h-full min-w-[2px] rounded-r-[4px]", TONE[row.tone ?? tone])}
              style={{ width: `${(Math.max(0, row.value) / max) * 100}%` }}
            />
          </div>
          )}
        </li>
      ))}
    </ol>
  );
}
