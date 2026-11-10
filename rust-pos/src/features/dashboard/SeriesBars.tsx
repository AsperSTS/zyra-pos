import type { SeriesPoint } from "../../bindings/SeriesPoint";
import { moneyShort } from "../../lib/format";

/** Barras SVG ligeras (sin librerías, sin sombras ni animaciones: la PC de la tienda no tiene GPU). */
export function SeriesBars({ points }: { points: SeriesPoint[] }) {
  const max = Math.max(1, ...points.map((p) => p.valueCents));
  const step = 100 / Math.max(1, points.length);
  const barWidth = Math.min(8, step * 0.7);
  return (
    <div className="space-y-2">
      <svg
        viewBox="0 0 100 50"
        preserveAspectRatio="none"
        className="h-40 w-full"
        role="img"
        aria-label={`Ventas por periodo, máximo ${moneyShort(max)}`}
      >
        <line x1="0" y1="49" x2="100" y2="49" stroke="currentColor" strokeWidth="0.4" className="text-line" />
        {points.map((p, i) => {
          const h = (p.valueCents / max) * 46;
          return (
            <rect
              key={`${p.label}-${i}`}
              x={i * step + (step - barWidth) / 2}
              y={49 - h}
              width={barWidth}
              height={Math.max(h, p.valueCents > 0 ? 0.8 : 0)}
              rx="0.8"
              className={p.isCurrent ? "fill-paper" : "fill-muted/50"}
            />
          );
        })}
      </svg>
      <div className="flex justify-between font-mono text-[10px] text-muted">
        <span>{points[0]?.label}</span>
        <span>{points[Math.floor(points.length / 2)]?.label}</span>
        <span>{points[points.length - 1]?.label}</span>
      </div>
    </div>
  );
}
