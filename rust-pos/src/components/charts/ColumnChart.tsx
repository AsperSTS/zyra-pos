import { useState } from "react";
import { usePhone } from "../../lib/usePhone";
import { cn } from "../ui";
import { axisTicks, labelIndexes, moneyCompact, niceMax } from "./scale";

export type ColumnTone = "main" | "forecast" | "partial" | "up" | "down";

export type ColumnPoint = {
  /** Etiqueta corta del eje ("9", "lun", "abr 2026"). */
  label: string;
  value: number;
  /** El tramo en curso (la hora, el día o el mes de ahora). */
  current?: boolean;
  /**
   * `main` datos, `forecast` estimación, `partial` tramo que aún no termina; `up` y `down`
   * cuando la columna se juzga contra su referencia (verde si la alcanza, rojo si no).
   */
  tone?: ColumnTone;
  /** Una rayita a esta altura: por ejemplo, lo vendido el mismo mes del año anterior. */
  reference?: number;
  /** Rango de una estimación: `[bajo, alto]`. */
  range?: [number, number];
};

type LegendKind = "main" | "forecast" | "partial" | "reference" | "average" | "up" | "down";

const SWATCH: Record<LegendKind, string> = {
  main: "h-2.5 w-2.5 rounded-[3px] bg-viz-main",
  forecast: "h-2.5 w-2.5 rounded-[3px] bg-viz-main-soft",
  partial: "h-2.5 w-2.5 rounded-[3px] bg-viz-main-soft",
  reference: "h-0.5 w-4 rounded-full bg-paper",
  average: "w-3 border-t border-muted/60",
  up: "h-2.5 w-2.5 rounded-[3px] bg-viz-pos",
  down: "h-2.5 w-2.5 rounded-[3px] bg-viz-neg",
};

const TONE: Record<ColumnTone, { soft: string; strong: string }> = {
  main: { soft: "bg-viz-main-soft", strong: "bg-viz-main" },
  forecast: { soft: "bg-viz-main-soft", strong: "bg-viz-main" },
  partial: { soft: "bg-viz-main-soft opacity-60", strong: "bg-viz-main-soft opacity-60" },
  // Juzgadas contra la referencia: el color ya dice algo, no se atenúan.
  up: { soft: "bg-viz-pos", strong: "bg-viz-pos" },
  down: { soft: "bg-viz-neg", strong: "bg-viz-neg" },
};

const PLOT = "h-40 md:h-44";

/**
 * Columnas de un valor en el tiempo. Responde «¿cuándo se vende más?»: la columna más alta va
 * en el color de la serie y con su cifra; las demás, en el tono suave. Puede llevar una línea
 * de promedio, una rayita de referencia por columna y rangos de estimación. Al pasar el
 * puntero o tocar una columna se ve su cifra; «Ver tabla» da todas.
 */
export function ColumnChart({
  points,
  name,
  format = moneyCompact,
  exact = format,
  average = true,
  legend = [],
  empty = "Sin ventas en este periodo.",
  axis,
}: {
  points: ColumnPoint[];
  /** Qué se mide, para el nombre accesible y la tabla ("Ventas por día"). */
  name: string;
  format?: (value: number) => string;
  /** Formato completo para la cifra al pasar el puntero y la tabla. */
  exact?: (value: number) => string;
  /** Línea de promedio de las columnas con datos. */
  average?: boolean;
  /** Qué significa cada marca que no sea la columna principal. */
  legend?: { kind: LegendKind; text: string }[];
  empty?: string;
  /**
   * Qué es el eje horizontal, centrado bajo sus etiquetas («Abril 2026» bajo 1…30, «Hora del
   * día» bajo 0…23). Sin él, «1, 6, 11» no dice si son días, horas o semanas.
   */
  axis?: string;
}) {
  const phone = usePhone();
  const [active, setActive] = useState<number | null>(null);
  const [table, setTable] = useState(false);

  const real = points.filter((p) => p.tone !== "forecast");
  const max = Math.max(0, ...points.map((p) => Math.max(p.value, p.reference ?? 0, p.range?.[1] ?? 0)));
  if (points.length === 0 || max === 0) {
    return <p className="py-8 text-center text-xs text-muted">{empty}</p>;
  }
  const top = niceMax(max);
  const tallest = Math.max(...points.map((p) => p.value));
  const peak = points.findIndex((p) => p.value === tallest);
  const withSales = real.filter((p) => p.value > 0);
  const mean = withSales.length ? withSales.reduce((sum, p) => sum + p.value, 0) / withSales.length : 0;
  // Pocas columnas llevan todas su etiqueta; con muchas, se reparten las que caben.
  // En el teléfono caben unas 7 etiquetas cortas («Lun») o 5 largas («May 25») sin encimarse.
  const longest = Math.max(...points.map((p) => p.label.length));
  const room = phone ? (longest <= 3 ? 7 : 5) : 12;
  const shown = new Set(labelIndexes(points.length, room));
  const labelled = active ?? peak;
  const at = points[labelled];
  // La cifra flotante se alinea hacia dentro en las orillas para no salirse de la tarjeta.
  const side = labelled < points.length * 0.2 ? "left" : labelled > points.length * 0.8 ? "right" : "center";
  // Puntos de la línea de meta en coordenadas 0–100 de la zona de columnas (centro de cada una).
  const targets = points.flatMap((p, i) =>
    p.reference !== undefined && p.reference > 0 ? [[((i + 0.5) / points.length) * 100, (1 - p.reference / top) * 100] as const] : [],
  );
  const keys: { kind: LegendKind; text: string }[] = [
    ...legend,
    ...(average && mean > 0 ? [{ kind: "average" as const, text: `Promedio ${format(Math.round(mean))}` }] : []),
  ];

  if (table) {
    return (
      <div>
        <div className={cn(PLOT, "overflow-y-auto")}>
          <table className="w-full text-xs">
            <caption className="sr-only">{name}</caption>
            <tbody className="divide-y divide-line-soft">
              {points.map((p, i) => (
                <tr key={`${p.label}-${i}`}>
                  <th scope="row" className="py-1.5 text-left font-normal text-muted">
                    {p.label}
                    {p.tone === "forecast" && " (estimado)"}
                    {p.tone === "partial" && " (en curso)"}
                  </th>
                  <td className="py-1.5 text-right font-semibold tabular-nums">{exact(p.value)}</td>
                  {points.some((q) => q.reference !== undefined) && (
                    <td className="py-1.5 pl-3 text-right tabular-nums text-muted">
                      {p.reference === undefined ? "—" : exact(p.reference)}
                    </td>
                  )}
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
    <figure aria-label={`${name}. Máximo ${exact(tallest)} en ${points[peak]?.label}.${mean > 0 ? ` Promedio ${exact(Math.round(mean))}.` : ""}`}>
      {keys.length > 0 && (
        <ul className="mb-9 flex flex-wrap items-center justify-end gap-x-3 gap-y-1 text-xs text-muted">
          {keys.map((k) => (
            <li key={k.text} className="inline-flex items-center gap-1.5">
              <span className={SWATCH[k.kind]} aria-hidden="true" />
              {k.text}
            </li>
          ))}
        </ul>
      )}
      <div className="flex gap-2">
        <div className={cn(PLOT, "relative w-12 shrink-0 text-right text-xs tabular-nums text-muted")} aria-hidden="true">
          {axisTicks(top).map((tick) => (
            <span key={tick} className="absolute right-0 -translate-y-1/2" style={{ top: `${(1 - tick / top) * 100}%` }}>
              {format(tick)}
            </span>
          ))}
        </div>
        <div className={cn(PLOT, "relative min-w-0 flex-1")} onPointerLeave={() => setActive(null)}>
          <div className="absolute inset-x-0 top-0 border-t border-line-soft" />
          <div className="absolute inset-x-0 top-1/2 border-t border-line-soft" />
          <div className="absolute inset-x-0 bottom-0 border-t border-line" />
          {average && mean > 0 && <div className="absolute inset-x-0 border-t border-muted/60" style={{ top: `${(1 - mean / top) * 100}%` }} />}
          <div className="absolute inset-0 flex items-end">
            {points.map((p, i) => {
              const tone = TONE[p.tone ?? "main"];
              return (
                // Zona completa de la columna, no solo la barra: es más fácil de atinar. No es un
                // botón: en teléfono los botones miden 48 px y aquí caben hasta 31 columnas.
                <div
                  key={`${p.label}-${i}`}
                  aria-hidden="true"
                  onPointerEnter={() => setActive(i)}
                  onPointerDown={() => setActive(i)}
                  className="relative flex h-full min-w-0 flex-1 items-end justify-center px-px"
                >
                  <span
                    className={cn("block w-[72%] max-w-6 min-w-[3px] rounded-t-[4px]", i === labelled ? tone.strong : tone.soft)}
                    style={{ height: `${(p.value / top) * 100}%`, minHeight: p.value > 0 ? 2 : 0 }}
                  />
                  {p.range && (
                    <span
                      className="absolute left-1/2 w-px -translate-x-1/2 bg-muted"
                      style={{ bottom: `${(p.range[0] / top) * 100}%`, height: `${((p.range[1] - p.range[0]) / top) * 100}%` }}
                    />
                  )}
                </div>
              );
            })}
          </div>
          {/* La meta es una línea continua que une la referencia de cada columna (no rayitas sueltas). */}
          {targets.length > 1 && (
            <svg className="pointer-events-none absolute inset-0 h-full w-full overflow-visible" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
              <polyline
                points={targets.map(([x, y]) => `${x},${y}`).join(" ")}
                fill="none"
                stroke="var(--color-paper)"
                strokeWidth={2}
                strokeLinejoin="round"
                strokeLinecap="round"
                vectorEffect="non-scaling-stroke"
              />
            </svg>
          )}
          {at && (
            <div
              className={cn(
                "pointer-events-none absolute z-10 mb-1.5 whitespace-nowrap text-xs leading-tight",
                side === "center" && "-translate-x-1/2 text-center",
                side === "right" && "-translate-x-full text-right",
              )}
              style={{
                left: `${((labelled + (side === "left" ? 0 : side === "right" ? 1 : 0.5)) / points.length) * 100}%`,
                bottom: `${(Math.max(at.value, at.range?.[1] ?? 0) / top) * 100}%`,
              }}
            >
              <span className="block font-semibold text-paper">{active === null ? format(at.value) : exact(at.value)}</span>
              <span className="block text-muted">
                {at.label}
                {at.tone === "forecast" && " · estimado"}
              </span>
            </div>
          )}
        </div>
      </div>
      <div className="ml-14 mt-1.5 flex text-xs text-muted" aria-hidden="true">
        {points.map((p, i) => (
          // La primera y la última etiqueta se alinean hacia dentro: centradas se salían de la tarjeta.
          <span
            key={`${p.label}-${i}`}
            className={cn(
              "flex min-w-0 flex-1",
              i === 0 ? "justify-start" : i === points.length - 1 ? "justify-end" : "justify-center",
              p.current && "font-semibold text-paper",
            )}
          >
            {shown.has(i) || p.current ? <span className="whitespace-nowrap">{p.label}</span> : null}
          </span>
        ))}
      </div>
      {axis && <div className="ml-14 mt-1 text-center text-xs font-semibold text-paper">{axis}</div>}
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
