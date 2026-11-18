import { keepPreviousData, useQuery } from "@tanstack/react-query";
import type { ForecastAnalysis } from "../../bindings/ForecastAnalysis";
import { api } from "../../api";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { Delta } from "../../components/charts/Delta";
import { RankedBars } from "../../components/charts/RankedBars";
import { cn } from "../../components/ui";
import { money } from "../../lib/format";
import { usePhone } from "../../lib/usePhone";
import { Loaded, Notice, shortMonth, useMoney } from "./Bits";
import { Section } from "./Overview";

type PlanMonth = { key: string; label: string; cents: number; low: number; high: number; lastYear: number | null };

/** Cada mes estimado junto a lo vendido el mismo mes del año anterior («2026-04» → «2025-04»). */
function planMonths(f: ForecastAnalysis): PlanMonth[] {
  const sold = new Map(f.history.map((h) => [h.month, h.cents]));
  return f.months.map((m) => {
    const [year, month] = m.month.split("-");
    const before = sold.get(`${Number(year) - 1}-${month}`);
    return { key: m.month, label: shortMonth(m.label), cents: m.cents, low: m.lowCents, high: m.highCents, lastYear: before ?? null };
  });
}

const pct = (now: number, before: number | null) => (before && before > 0 ? ((now - before) / before) * 100 : null);

/**
 * Teléfono: un renglón por mes con la cifra a la vista. Doce columnas con rango no se leen a
 * 360 px; aquí se lee cuánto se espera, entre cuánto y cuánto, y contra el año anterior.
 */
function MonthRows({ months }: { months: PlanMonth[] }) {
  const fmt = useMoney();
  const max = Math.max(1, ...months.map((m) => m.high));
  const top = Math.max(...months.map((m) => m.cents));
  return (
    <ol className="divide-y divide-line-soft">
      {months.map((m) => (
        <li key={m.key} className="py-2 first:pt-0 last:pb-0">
          <div className="flex items-baseline justify-between gap-3 text-[13px]">
            <span className={cn(m.cents === top && "font-semibold")}>{m.label}</span>
            <span className="font-semibold tabular-nums">{fmt(m.cents)}</span>
          </div>
          {/* Barra del estimado sobre su rango (banda clara): dónde caería probablemente. */}
          <div className="relative mt-1 h-1.5 rounded-full bg-viz-track/60" aria-hidden="true">
            <span className="absolute inset-y-0 rounded-full bg-viz-main-soft/50" style={{ left: `${(m.low / max) * 100}%`, width: `${((m.high - m.low) / max) * 100}%` }} />
            <span className={cn("absolute inset-y-0 left-0 rounded-full", m.cents === top ? "bg-viz-main" : "bg-viz-main-soft")} style={{ width: `${(m.cents / max) * 100}%` }} />
          </div>
          {/* Rango probable y, solo si difiere, el cambio contra el mismo mes del año anterior. */}
          <div className="mt-0.5 flex justify-between gap-2 whitespace-nowrap text-xs text-muted">
            <span className="tabular-nums">
              {fmt(m.low)} a {fmt(m.high)}
            </span>
            {m.lastYear !== null && Math.abs(pct(m.cents, m.lastYear) ?? 0) >= 1 && <Delta pct={pct(m.cents, m.lastYear)} against="año anterior" className="!text-xs" />}
          </div>
        </li>
      ))}
    </ol>
  );
}

function Forecast({ f }: { f: ForecastAnalysis }) {
  const phone = usePhone();
  const fmt = useMoney();
  const months = planMonths(f);
  const expected = months.reduce((sum, m) => sum + m.cents, 0);
  const lastYear = f.history.slice(-12).reduce((sum, m) => sum + m.cents, 0);
  const change = pct(expected, lastYear);
  return (
    <Section
      title="Próximos 12 meses"
      note={f.method ? `Método: ${f.method}` : undefined}
      help={
        <>
          <p>Cada columna es la venta estimada del mes; la marca indica lo vendido el mismo mes del año anterior.</p>
          <p>Es una estimación, no un compromiso: supone un comportamiento similar al de años anteriores.</p>
        </>
      }
    >
      {/* La respuesta primero: cuánto se espera vender en total. */}
      <div className="mb-3">
        <div className="text-3xl font-semibold tracking-tight">{fmt(expected)}</div>
        {change !== null && <Delta pct={change} against="los últimos 12 meses" className="!text-xs" />}
      </div>
      {phone ? (
        <MonthRows months={months} />
      ) : (
        <ColumnChart
          name="Venta estimada por mes"
          exact={money}
          average={false}
          legend={[
            { kind: "forecast", text: "Estimado" },
            { kind: "reference", text: "Mismo mes del año anterior" },
          ]}
          points={months.map((m) => ({ label: m.label, value: m.cents, tone: "forecast" as const, reference: m.lastYear ?? undefined }))}
        />
      )}
    </Section>
  );
}

/** Plan: qué se espera de los próximos doce meses. */
export function PlanSection() {
  const query = useQuery({ queryKey: ["analysis", "forecast"], queryFn: () => api.analysisForecast(), placeholderData: keepPreviousData });
  return (
    <Loaded query={query}>
      {(f) => (
        <>
          {f.months.length > 0 && <Forecast f={f} />}
          {f.backtest.length > 0 && (
            <Section
              title="Precisión de cada método"
              note="Error al estimar meses ya conocidos. Menor es mejor"
              help={<p>Se utiliza el método con menor error. Un error de 10% indica que, en promedio, la estimación difiere en una décima parte de lo vendido.</p>}
            >
              <RankedBars
                empty=""
                rows={[...f.backtest]
                  .sort((a, b) => a.errorPct - b.errorPct)
                  .map((b) => ({
                    key: b.method,
                    name: b.method,
                    value: b.errorPct,
                    figure: `${b.errorPct.toFixed(0)}% de error`,
                    detail: b.chosen ? "En uso" : undefined,
                    // El método en uso se destaca; los demás son la comparación.
                    tone: b.chosen ? ("main" as const) : ("neutral" as const),
                  }))}
              />
            </Section>
          )}
          {f.notes.map((n) => (
            <Notice key={n} lead="Aviso:">
              {n}
            </Notice>
          ))}
        </>
      )}
    </Loaded>
  );
}
