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
 * Columnas hacia arriba o hacia abajo de una línea base: lo que está sobre lo normal en azul,
 * lo que está debajo en rojo. La dirección y la etiqueta dicen lo mismo que el color.
 */
export function DivergingColumns({ points, name }: { points: DivergingPoint[]; name: string }) {
  const reach = Math.max(10, ...points.map((p) => Math.abs(p.delta ?? 0)));
  const summary = points
    .filter((p) => p.delta !== null)
    .map((p) => `${p.label} ${p.delta! >= 0 ? "+" : ""}${p.delta!.toFixed(0)}%`)
    .join(", ");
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
              <div className="mt-1 truncate text-[11px] text-muted">{p.label}</div>
              <div className={cn("text-[11px] tabular-nums", p.tag ? "font-semibold text-paper" : "text-muted")}>
                {p.delta === null ? "—" : `${p.delta >= 0 ? "+" : ""}${p.delta.toFixed(0)}%`}
              </div>
              <div className="h-4 truncate text-[11px] text-muted">{p.tag}</div>
            </div>
          );
        })}
      </div>
    </figure>
  );
}
