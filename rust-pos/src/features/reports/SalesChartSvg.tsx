import { dayLabel } from "../../lib/format";
import { useMemo } from "react";

interface DayData {
  day: string;
  total_cents: number;
  count: number;
}

export function SalesChartSvg({ data }: { data: DayData[] }) {
  const max = useMemo(() => {
    if (!data || data.length === 0) return 1;
    return Math.max(1, ...data.map((d) => d.total_cents));
  }, [data]);

  if (!data || data.length === 0) {
    return (
      <div className="py-8 text-center text-xs text-muted">
        Sin datos de ventas en este rango.
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {/* Gráfica de barras SVG ligera y responsiva */}
      <div className="relative h-44 w-full">
        <svg viewBox="0 0 100 60" preserveAspectRatio="none" className="h-full w-full overflow-visible">
          {/* Líneas horizontales de guía */}
          <line x1="0" y1="10" x2="100" y2="10" stroke="#333" strokeDasharray="1,2" strokeWidth="0.5" />
          <line x1="0" y1="35" x2="100" y2="35" stroke="#333" strokeDasharray="1,2" strokeWidth="0.5" />
          <line x1="0" y1="58" x2="100" y2="58" stroke="#444" strokeWidth="0.5" />

          {/* Barras verticales */}
          {data.map((d, i) => {
            const barWidth = Math.min(8, 70 / Math.max(1, data.length));
            const step = 100 / Math.max(1, data.length);
            const x = i * step + (step - barWidth) / 2;
            const h = (d.total_cents / max) * 48;
            const y = 58 - h;
            return (
              <g key={d.day}>
                <rect
                  x={x}
                  y={y}
                  width={barWidth}
                  height={Math.max(1, h)}
                  rx="1"
                  className="fill-lime/80 hover:fill-lime transition-colors"
                />
              </g>
            );
          })}
        </svg>
      </div>

      {/* Etiquetas de fechas */}
      <div className="flex justify-between text-[10px] text-muted font-mono">
        {data.length > 0 && <span>{dayLabel(data[0]?.day ?? "")}</span>}
        {data.length > 2 && <span>{dayLabel(data[Math.floor(data.length / 2)]?.day ?? "")}</span>}
        {data.length > 1 && <span>{dayLabel(data[data.length - 1]?.day ?? "")}</span>}
      </div>
    </div>
  );
}
