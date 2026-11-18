import { usePhone } from "../../lib/usePhone";
import { cn } from "../ui";

export type DivergingPoint = {
  key: string;
  label: string;
  /** Diferencia contra lo normal, en puntos (+25 = 25 % arriba). `null` = sin datos. */
  delta: number | null;
  /** Texto bajo la columna cuando destaca ("fuerte", "flojo"). */
  tag?: string;
};

/**
 * Columnas hacia arriba o hacia abajo de una línea base: lo que está sobre lo normal en verde,
 * lo que está debajo en rojo. La dirección y la etiqueta dicen lo mismo que el color.
 */
export function DivergingColumns({ points, name }: { points: DivergingPoint[]; name: string }) {
  const phone = usePhone();
  const reach = Math.max(10, ...points.map((p) => Math.abs(p.delta ?? 0)));
  const summary = points
    .filter((p) => p.delta !== null)
    .map((p) => `${p.label} ${p.delta! >= 0 ? "+" : ""}${p.delta!.toFixed(0)}%`)
    .join(", ");
  const pct = (d: number) => `${d >= 0 ? "+" : ""}${d.toFixed(0)}%`;
  // Teléfono: doce columnas no caben con su cifra. Un renglón por mes, barra a la derecha
  // (más que lo normal) o a la izquierda (menos), con la cifra siempre legible.
  if (phone) {
    return (
      <figure aria-label={`${name}. ${summary}`}>
        <ol className="space-y-1" aria-hidden="true">
          {points.map((p) => {
            const size = p.delta === null ? 0 : (Math.abs(p.delta) / reach) * 100;
            const up = (p.delta ?? 0) >= 0;
            return (
              <li key={p.key} className="grid grid-cols-[2.25rem_1fr_1fr_3.25rem] items-center gap-x-1 text-xs">
                <span className="text-muted">{p.label}</span>
                <span className="flex h-3 justify-end border-r border-line">
                  {!up && <span className="block h-full rounded-l-[3px] bg-viz-neg" style={{ width: `${size}%`, minWidth: 2 }} />}
                </span>
                <span className="flex h-3">
                  {up && p.delta !== null && <span className="block h-full rounded-r-[3px] bg-viz-pos" style={{ width: `${size}%`, minWidth: 2 }} />}
                </span>
                <span className={cn("text-right tabular-nums", p.tag ? "font-semibold text-paper" : "text-muted")}>
                  {p.delta === null ? "—" : pct(p.delta)}
                </span>
              </li>
            );
          })}
        </ol>
      </figure>
    );
  }
  return (
    <figure aria-label={`${name}. ${summary}`}>
      <div className="flex" aria-hidden="true">
        {points.map((p) => {
          const size = p.delta === null ? 0 : (Math.abs(p.delta) / reach) * 100;
          const up = (p.delta ?? 0) >= 0;
          return (
            <div key={p.key} className="min-w-0 flex-1 text-center">
              <div className="flex h-14 items-end justify-center">
                {up && p.delta !== null && (
                  <span className="block w-[64%] max-w-6 rounded-t-[4px] bg-viz-pos" style={{ height: `${size}%`, minHeight: 2 }} />
                )}
              </div>
              <div className="border-t border-line" />
              <div className="flex h-14 items-start justify-center">
                {!up && <span className="block w-[64%] max-w-6 rounded-b-[4px] bg-viz-neg" style={{ height: `${size}%`, minHeight: 2 }} />}
              </div>
              <div className="mt-1 truncate text-xs text-muted">{p.label}</div>
              <div className={cn("text-xs tabular-nums", p.tag ? "font-semibold text-paper" : "text-muted")}>
                {p.delta === null ? "—" : `${p.delta >= 0 ? "+" : ""}${p.delta.toFixed(0)}%`}
              </div>
              <div className="h-4 truncate text-xs text-muted">{p.tag}</div>
            </div>
          );
        })}
      </div>
    </figure>
  );
}
