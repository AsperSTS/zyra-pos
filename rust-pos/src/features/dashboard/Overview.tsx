import type { ReactNode } from "react";
import type { DashboardData } from "../../bindings/DashboardData";
import type { Metric } from "../../bindings/Metric";
import type { SeasonProfile } from "../../bindings/SeasonProfile";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { Delta } from "../../components/charts/Delta";
import { DivergingColumns } from "../../components/charts/DivergingColumns";
import { RankedBars } from "../../components/charts/RankedBars";
import { SegmentedBar } from "../../components/charts/SegmentedBar";
import { Button, Card, Empty } from "../../components/ui";
import { money, paymentLabel, qty } from "../../lib/format";

export type PeriodKind = "hoy" | "semana" | "mes" | "anio";

/** Qué muestra cada columna según el periodo. */
const SERIES_NAME: Record<PeriodKind, string> = {
  hoy: "Ventas por hora",
  semana: "Ventas por día",
  mes: "Ventas por día",
  anio: "Ventas por mes",
};

/** Orden fijo de las formas de pago: cada una conserva su color aunque cambie el periodo. */
const PAYMENT_ORDER = ["efectivo", "tarjeta", "transferencia", "fiado", "anticipo", "mixto"];

export function Section({
  title,
  note,
  help,
  children,
  className,
}: {
  title: string;
  note?: ReactNode;
  /** Explicación en palabras sencillas, plegada bajo «Cómo interpretar esto». */
  help?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    // min-w-0: dentro de una cuadrícula, un nombre largo no ensancha la tarjeta fuera de la pantalla.
    <Card className={`min-w-0 p-4 ${className ?? ""}`}>
      <h2 className="text-sm font-semibold">{title}</h2>
      {note && <p className="mt-0.5 text-xs text-muted">{note}</p>}
      <div className="mt-3">{children}</div>
      {help && (
        <details className="mt-3 border-t border-line-soft pt-1 text-xs">
          <summary className="cursor-pointer py-2 font-semibold text-muted">Cómo interpretar esto</summary>
          <div className="space-y-1.5 pb-1 leading-relaxed text-muted">{help}</div>
        </details>
      )}
    </Card>
  );
}

/** Cifra secundaria: nombre, valor y cambio contra el periodo anterior. */
function Kpi({ label, value, metric, against, note }: { label: string; value: string; metric: Metric; against: string; note?: string }) {
  return (
    <div className="px-4 py-3 lg:py-4">
      <div className="flex items-center justify-between gap-3 lg:block">
        <div className="min-w-0">
          <div className="text-[13px] text-muted">{label}</div>
          {/* Teléfono: el cambio va bajo el nombre; escritorio: bajo la cifra. */}
          <div className="lg:hidden">
            <Delta pct={metric.changePct} against={against} />
          </div>
        </div>
        <div className="shrink-0 text-right lg:mt-1 lg:text-left">
          <div className="text-lg font-semibold tracking-tight lg:text-2xl">{value}</div>
          <div className="hidden lg:block">
            <Delta pct={metric.changePct} against={against} />
          </div>
        </div>
      </div>
      {/* La nota ocupa todo el ancho: en el teléfono no aprieta al cambio contra el periodo anterior. */}
      {note && <div className="mt-1 text-xs text-muted">{note}</div>}
    </div>
  );
}

/** «¿Cómo voy?»: las ventas del periodo como cifra principal y tres cifras de apoyo. */
function Headline({ data, against }: { data: DashboardData; against: string }) {
  const coverage = data.costCoveragePct !== null && data.costCoveragePct < 100 ? `Costo conocido en ${data.costCoveragePct.toFixed(0)}% de las ventas` : undefined;
  const margin = data.marginPct !== null ? `Margen ${data.marginPct.toFixed(0)}%` : undefined;
  return (
    <Card className="overflow-hidden lg:grid lg:grid-cols-[1.5fr_1fr_1fr_1fr] lg:divide-x lg:divide-line">
      <div className="border-b border-line px-4 py-4 lg:border-b-0">
        <div className="text-[13px] text-muted">Ventas</div>
        <div className="mt-0.5 text-4xl font-semibold tracking-tight lg:text-5xl">{money(data.revenue.value)}</div>
        <Delta pct={data.revenue.changePct} against={against} className="mt-1.5 !text-xs" />
        {data.refundsCents > 0 && <div className="mt-1 text-xs text-muted">Ya descontadas las devoluciones: {money(data.refundsCents)}</div>}
      </div>
      <div className="divide-y divide-line lg:contents lg:divide-y-0">
        <Kpi label="Tickets" value={String(data.tickets.value)} metric={data.tickets} against={against} />
        <Kpi label="Ticket promedio" value={money(data.avgTicket.value)} metric={data.avgTicket} against={against} />
        {data.profit && <Kpi label="Utilidad" value={money(data.profit.value)} metric={data.profit} against={against} note={coverage ?? margin} />}
      </div>
    </Card>
  );
}

/** Cifras y gráficas del periodo elegido. `against` nombra el periodo con que se compara. */
export function Overview({
  data,
  kind,
  against,
  axis,
  onViewLast,
}: {
  data: DashboardData;
  kind: PeriodKind;
  against: string;
  /** Nombre del periodo bajo el eje de la gráfica («Abril 2026»). */
  axis?: string;
  /** Ir al último mes con ventas, cuando el periodo elegido no tiene ninguna. */
  onViewLast?: () => void;
}) {
  const empty = data.tickets.value === 0 && data.refundsCents === 0;
  if (empty) {
    return (
      <Empty
        title="Sin ventas en este periodo"
        hint={onViewLast ? "Hay ventas en periodos anteriores." : "Cuando haya ventas aparecerán aquí."}
        action={onViewLast && <Button variant="secondary" onClick={onViewLast}>Ver el último mes con ventas</Button>}
      />
    );
  }
  return (
    <>
      <Headline data={data} against={against} />
          <div className="grid gap-4 lg:grid-cols-3 lg:items-start">
            <Section
              title={SERIES_NAME[kind]}
              note={data.busiestHour ? `Hora con más ventas: ${data.busiestHour}` : undefined}
              className="lg:col-span-2"
            >
              <ColumnChart
                name={SERIES_NAME[kind]}
                exact={money}
                axis={axis}
                points={data.series.map((p) => ({ label: p.label, value: p.valueCents, current: p.isCurrent }))}
              />
            </Section>
            <Section title="Formas de pago" note="Cómo se cobró lo vendido">
              <SegmentedBar
                order={PAYMENT_ORDER}
                empty="Sin cobros en este periodo."
                segments={data.payments.map((p) => ({ key: p.method, name: paymentLabel(p.method), value: p.totalCents, figure: money(p.totalCents) }))}
              />
            </Section>
          </div>
          <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
            <Section title="Productos que más venden" note="Por dinero vendido">
              <RankedBars
                empty="Sin productos vendidos en este periodo."
                rows={data.topProducts.slice(0, 8).map((p, i) => ({
                  key: `${p.productId ?? p.name}-${i}`,
                  name: p.name,
                  value: p.revenueCents,
                  figure: money(p.revenueCents),
                  detail: `${qty(p.qtyMilli)} ${p.qtyMilli === 1000 ? "vendido" : "vendidos"}`,
                }))}
              />
            </Section>
            <Section title="Categorías" note="Parte de las ventas que aporta cada una">
              <RankedBars
                empty="Sin categorías con ventas."
                rows={data.categories.slice(0, 8).map((c) => ({
                  key: c.name,
                  name: c.name,
                  value: c.revenueCents,
                  figure: money(c.revenueCents),
                  detail: `${c.sharePct.toFixed(0)}%`,
                }))}
              />
            </Section>
          </div>
    </>
  );
}

/** Meses fuertes y flojos del año contra un mes normal (índice 100). */
export function Seasons({ seasons }: { seasons: SeasonProfile }) {
  return (
    <Section
      title="Temporadas"
      note="Cada mes contra un mes promedio"
      help={<p>Verde: ese mes se vende más que en un mes promedio. Rojo: se vende menos. Sirve para surtir antes de los meses fuertes.</p>}
    >
      <DivergingColumns
        name="Ventas de cada mes contra un mes normal"
        points={seasons.months.map((m) => ({
          key: String(m.month),
          label: m.name.slice(0, 3),
          delta: m.index === null ? null : m.index - 100,
          tag: m.kind === "normal" ? undefined : m.kind,
        }))}
      />
      {seasons.notes.map((n) => (
        <p key={n} className="mt-2 text-xs text-muted">
          {n}
        </p>
      ))}
    </Section>
  );
}
