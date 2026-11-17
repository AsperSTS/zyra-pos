import { useState } from "react";
import { usePhone } from "../../lib/usePhone";
import { cn } from "../ui";
import { axisTicks, labelIndexes, moneyCompact, niceMax } from "./scale";

export type ColumnPoint = {
  /** Etiqueta corta del eje ("9", "lun", "12-abr"). */
  label: string;
  value: number;
  /** El tramo en curso (la hora, el día o el mes de ahora). */
  current?: boolean;
};

const PLOT = "h-44";

/**
 * Columnas de un valor en el tiempo. Responde «¿cuándo se vende más?»: la columna más alta va
 * en el color de la serie y con su cifra; las demás, en el tono suave. Una línea marca el
 * promedio. Al pasar el puntero o tocar una columna se ve su cifra; «Ver tabla» da todas.
 */
export function ColumnChart({
  points,
  name,
  format = moneyCompact,
  exact = format,
}: {
  points: ColumnPoint[];
  /** Qué se mide, para el nombre accesible y la tabla ("Ventas por día"). */
  name: string;
  format?: (value: number) => string;
  /** Formato completo para la cifra al pasar el puntero y la tabla. */
  exact?: (value: number) => string;
}) {
  const phone = usePhone();
  const [active, setActive] = useState<number | null>(null);
  const [table, setTable] = useState(false);

  const max = Math.max(0, ...points.map((p) => p.value));
  if (points.length === 0 || max === 0) {
    return <p className="py-8 text-center text-xs text-muted">Sin ventas en este periodo.</p>;
  }
  const top = niceMax(max);
  const peak = points.findIndex((p) => p.value === max);
  const withSales = points.filter((p) => p.value > 0);
  const average = withSales.reduce((sum, p) => sum + p.value, 0) / withSales.length;
  const shown = new Set(labelIndexes(points.length, phone ? 5 : 12));
  const labelled = active ?? peak;
  const at = points[labelled];
  // La cifra flotante se alinea hacia dentro en las orillas para no salirse de la tarjeta.
  const side = labelled < points.length * 0.2 ? "left" : labelled > points.length * 0.8 ? "right" : "center";

  if (table) {
    return (
      <div>
        <div className={cn(PLOT, "overflow-y-auto")}>
          <table className="w-full text-xs">
            <caption className="sr-only">{name}</caption>
            <tbody className="divide-y divide-line-soft">
              {points.map((p, i) => (
                <tr key={`${p.label}-${i}`}>
                  <th scope="row" className="py-1.5 text-left font-normal text-muted">{p.label}</th>
                  <td className="py-1.5 text-right font-semibold tabular-nums">{exact(p.value)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <ViewToggle table onClick={() => setTable(false)} />
      </div>
    );
  }

  return (
    <figure aria-label={`${name}. Máximo ${exact(max)} en ${points[peak]?.label}. Promedio ${exact(Math.round(average))}.`}>
      {/* La línea del promedio se nombra aquí, no sobre las barras. El espacio de abajo es
          para la cifra de la columna más alta. */}
      <div className="mb-9 flex items-center justify-end gap-1.5 text-[11px] text-muted">
        <span className="w-4 border-t border-muted/60" aria-hidden="true" />
        Promedio {format(Math.round(average))}
      </div>
      <div className="flex gap-2">
        <div className={cn(PLOT, "relative w-12 shrink-0 text-right text-[11px] tabular-nums text-muted")} aria-hidden="true">
          {axisTicks(max).map((tick) => (
            <span key={tick} className="absolute right-0 -translate-y-1/2" style={{ top: `${(1 - tick / top) * 100}%` }}>
              {format(tick)}
            </span>
          ))}
        </div>
        <div className={cn(PLOT, "relative min-w-0 flex-1")} onPointerLeave={() => setActive(null)}>
          <div className="absolute inset-x-0 top-0 border-t border-line-soft" />
          <div className="absolute inset-x-0 top-1/2 border-t border-line-soft" />
          <div className="absolute inset-x-0 bottom-0 border-t border-line" />
          <div className="absolute inset-x-0 border-t border-muted/60" style={{ top: `${(1 - average / top) * 100}%` }} />
          <div className="absolute inset-0 flex items-end">
            {points.map((p, i) => (
              // Zona completa de la columna, no solo la barra: es más fácil de atinar. No es un
              // botón: en teléfono los botones miden 48 px y aquí caben hasta 31 columnas.
              <div
                key={`${p.label}-${i}`}
                aria-hidden="true"
                onPointerEnter={() => setActive(i)}
                onPointerDown={() => setActive(i)}
                className="flex h-full min-w-0 flex-1 items-end justify-center px-px"
              >
                <span
                  className={cn(
                    "block w-[72%] max-w-6 min-w-[3px] rounded-t-[4px]",
                    i === labelled ? "bg-viz-main" : "bg-viz-main-soft",
                  )}
                  style={{ height: `${(p.value / top) * 100}%`, minHeight: p.value > 0 ? 2 : 0 }}
                />
              </div>
            ))}
          </div>
          {at && (
            <div
              className={cn(
                "pointer-events-none absolute z-10 mb-1.5 whitespace-nowrap text-[11px] leading-tight",
                side === "center" && "-translate-x-1/2 text-center",
                side === "right" && "-translate-x-full text-right",
              )}
              style={{
                left: `${((labelled + (side === "left" ? 0 : side === "right" ? 1 : 0.5)) / points.length) * 100}%`,
                bottom: `${(at.value / top) * 100}%`,
              }}
            >
              <span className="block font-semibold text-paper">{active === null ? format(at.value) : exact(at.value)}</span>
              <span className="block text-muted">{at.label}</span>
            </div>
          )}
        </div>
      </div>
      <div className="ml-14 mt-1.5 flex text-[11px] text-muted" aria-hidden="true">
        {points.map((p, i) => (
          <span key={`${p.label}-${i}`} className={cn("min-w-0 flex-1 text-center", p.current && "font-semibold text-paper")}>
            {shown.has(i) || p.current ? <span className="whitespace-nowrap">{p.label}</span> : null}
          </span>
        ))}
      </div>
      <ViewToggle onClick={() => setTable(true)} />
    </figure>
  );
}

function ViewToggle({ table = false, onClick }: { table?: boolean; onClick: () => void }) {
  return (
    <div className="mt-1 flex justify-end">
      <button type="button" onClick={onClick} className="rounded-lg px-2 text-xs font-semibold text-muted underline-offset-2 hover:text-paper hover:underline">
        {table ? "Ver gráfica" : "Ver tabla"}
      </button>
    </div>
  );
}
