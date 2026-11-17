import type { ReactNode } from "react";

export type RankedRow = {
  key: string;
  name: string;
  /** Lo que da el largo de la barra. */
  value: number;
  /** Cifra al final del renglón ("$1,250.00"). */
  figure: string;
  /** Detalle junto al nombre ("12 pzas", "34%"). */
  detail?: ReactNode;
};

/**
 * Barras ordenadas de mayor a menor, un solo color: sirven para comparar partes entre sí
 * (productos, categorías). Cada renglón lleva nombre, cifra y barra desde la misma línea base.
 */
export function RankedBars({ rows, empty }: { rows: RankedRow[]; empty: string }) {
  if (rows.length === 0) return <p className="py-6 text-center text-xs text-muted">{empty}</p>;
  const max = Math.max(1, ...rows.map((r) => r.value));
  // Un detalle corto va junto al nombre; uno largo, en su propio renglón (no se corta).
  const longDetail = (row: RankedRow) => typeof row.detail === "string" && row.detail.length > 18;
  return (
    <ol className="space-y-2.5">
      {rows.map((row) => (
        <li key={row.key}>
          <div className="flex items-baseline justify-between gap-3 text-[13px]">
            <span className="min-w-0 truncate">
              {row.name}
              {row.detail && !longDetail(row) && <span className="ml-2 text-[11px] text-muted">{row.detail}</span>}
            </span>
            <span className="shrink-0 font-semibold tabular-nums">{row.figure}</span>
          </div>
          {row.detail && longDetail(row) && <div className="truncate text-[11px] text-muted">{row.detail}</div>}
          <div className="mt-1 h-2">
            <div className="h-full min-w-[2px] rounded-r-[4px] bg-viz-main" style={{ width: `${(Math.max(0, row.value) / max) * 100}%` }} />
          </div>
        </li>
      ))}
    </ol>
  );
}
