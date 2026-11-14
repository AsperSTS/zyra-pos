import { useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { DashboardData } from "../../bindings/DashboardData";
import type { Insight } from "../../bindings/Insight";
import type { Metric } from "../../bindings/Metric";
import type { SeasonProfile } from "../../bindings/SeasonProfile";
import { Badge, Card, Empty, Spinner, Stat, cn } from "../../components/ui";
import { money, paymentLabel, periodBounds, severityLabel } from "../../lib/format";
import { PeriodPicker } from "../../components/PeriodPicker";
import { SeriesBars } from "./SeriesBars";
import { Skeleton, StatSkeletons } from "../../components/Skeleton";

type Period = "hoy" | "semana" | "mes" | "anio";

const PERIODS: { id: Period; label: string; previous: string }[] = [
  { id: "hoy", label: "Hoy", previous: "ayer a la misma hora" },
  { id: "semana", label: "Semana", previous: "la semana pasada, mismo tramo" },
  { id: "mes", label: "Mes", previous: "el mes pasado, mismo tramo" },
  { id: "anio", label: "Año", previous: "el año pasado, mismo tramo" },
];

const SEVERITY_TONE = { urgente: "danger", atencion: "warn", info: "info", bueno: "lime" } as const;

/** Tendencia honesta: sin porcentaje cuando antes fue cero o el registro anterior está incompleto. */
function trend(metric: Metric, previousLabel: string): string {
  if (metric.changePct === null) return "Sin comparación disponible";
  const sign = metric.changePct >= 0 ? "+" : "";
  return `${sign}${metric.changePct.toFixed(0)}% vs ${previousLabel}`;
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <Card className="space-y-3 p-4">
      <h2 className="text-sm font-semibold">{title}</h2>
      {children}
    </Card>
  );
}

export function DashboardScreen() {
  const [period, setPeriod] = useState<Period>("hoy");
  // Mes ("2026-04") o año ("2026") elegido en la lista; vacío = hasta ahora.
  const [picked, setPicked] = useState("");
  // Un mes se ve como "Mes" y un año como "Año", anclados al último instante de ese periodo.
  const shownPeriod: Period = picked ? (picked.includes("-") ? "mes" : "anio") : period;
  const anchor = picked ? periodBounds(picked)[1] : null;
  // Caché por periodo: volver al Panel o a un periodo ya visto se pinta al instante y se
  // actualiza en segundo plano; mientras llega otro periodo se queda el anterior a la vista.
  const dashboard = useQuery({
    queryKey: ["dashboard", shownPeriod, picked],
    queryFn: () => api.dashboard(shownPeriod, anchor),
    placeholderData: keepPreviousData,
  });
  // Insights y temporadas requieren permiso propio: si falta, simplemente no se muestran.
  const insightsQuery = useQuery({
    queryKey: ["dashboard", "insights", 30],
    queryFn: () => api.insights(30),
    retry: false,
    staleTime: 5 * 60_000,
  });
  const seasonsQuery = useQuery({
    queryKey: ["dashboard", "seasons"],
    queryFn: () => api.seasons(),
    retry: false,
    staleTime: 30 * 60_000,
  });
  const data: DashboardData | undefined = dashboard.data;
  const error = dashboard.error ? String(dashboard.error) : "";
  const insights: Insight[] = insightsQuery.data ?? [];
  const seasons: SeasonProfile | null = seasonsQuery.data ?? null;

  const label = picked
    ? picked.includes("-")
      ? "el mes anterior"
      : "el año anterior"
    : (PERIODS.find((p) => p.id === period)?.previous ?? "");

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Panel</h1>
            <p className="flex items-center gap-1.5 text-xs text-muted">
              Cómo va el negocio comparado con {label}.
              {dashboard.isFetching && data && <Spinner className="h-3 w-3" />}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Periodo">
            <PeriodPicker value={picked} onChange={setPicked} />
            {PERIODS.map((p) => (
              <button
                key={p.id}
                aria-pressed={!picked && period === p.id}
                onClick={() => {
                  setPicked("");
                  setPeriod(p.id);
                }}
                className={cn(
                  "min-h-10 rounded-lg border px-3 text-[13px] font-semibold transition-colors",
                  !picked && period === p.id
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-line bg-card text-muted hover:text-paper",
                )}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="flex-1 space-y-4 overflow-y-auto px-4 py-4 md:px-6">
      {error && (
        <p role="alert" className="text-sm text-danger">
          No se pudo cargar el panel: {error}
        </p>
      )}
      {!data && !error && (
        <div className="space-y-4" aria-busy="true" aria-label="Cargando panel">
          <StatSkeletons />
          <div className="grid gap-4 lg:grid-cols-2">
            <Skeleton className="h-56 rounded-2xl" />
            <Skeleton className="h-56 rounded-2xl" />
          </div>
        </div>
      )}
      {data && (
        <>
          {data.alerts.map((a) => (
            <Card key={a.key} className="p-4 text-sm">
              <Badge tone="warn">{a.title}</Badge> <span className="text-muted">{a.detail}</span>
            </Card>
          ))}
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Stat label="Ventas" value={money(data.revenue.value)} hint={trend(data.revenue, label)} />
            <Stat label="Tickets" value={String(data.tickets.value)} hint={trend(data.tickets, label)} />
            <Stat label="Ticket promedio" value={money(data.avgTicket.value)} hint={trend(data.avgTicket, label)} />
            {data.profit && (
              <Stat
                label="Utilidad"
                value={money(data.profit.value)}
                hint={
                  data.costCoveragePct !== null && data.costCoveragePct < 100
                    ? `Costo conocido en ${data.costCoveragePct.toFixed(0)}% de las ventas`
                    : trend(data.profit, label)
                }
              />
            )}
          </div>
          {data.tickets.value === 0 && data.refundsCents === 0 ? (
            <Empty title="Sin ventas en este periodo" hint="Cuando haya ventas aparecerán aquí." />
          ) : (
            <div className="grid gap-4 lg:grid-cols-2">
              <Section title="Ventas">
                <SeriesBars points={data.series} />
                {data.busiestHour && <p className="text-xs text-muted">Hora más fuerte: {data.busiestHour}</p>}
              </Section>
              <Section title="Productos que más venden">
                <ul className="space-y-2 text-sm">
                  {data.topProducts.map((p) => (
                    <li key={`${p.productId}-${p.name}`} className="flex justify-between gap-3">
                      <span className="truncate">{p.name}</span>
                      <span className="tabular-nums">{money(p.revenueCents)}</span>
                    </li>
                  ))}
                </ul>
              </Section>
              <Section title="Categorías">
                <ul className="space-y-2 text-sm">
                  {data.categories.map((c) => (
                    <li key={c.name} className="flex justify-between gap-3">
                      <span>{c.name}</span>
                      <span className="tabular-nums">{c.sharePct.toFixed(0)}%</span>
                    </li>
                  ))}
                </ul>
              </Section>
              <Section title="Formas de pago">
                <ul className="space-y-2 text-sm">
                  {data.payments.map((p) => (
                    <li key={p.method} className="flex justify-between gap-3">
                      <span>{paymentLabel(p.method)}</span>
                      <span className="tabular-nums">{money(p.totalCents)}</span>
                    </li>
                  ))}
                </ul>
              </Section>
            </div>
          )}
        </>
      )}

      {insights.length > 0 && (
        <Section title="Lo que conviene atender (últimos 30 días)">
          <ul className="space-y-3">
            {insights.map((i) => (
              <li key={i.title} className="space-y-1 text-sm">
                <div className="flex items-start gap-2">
                  <Badge tone={SEVERITY_TONE[i.severity as keyof typeof SEVERITY_TONE] ?? "muted"}>{severityLabel(i.severity)}</Badge>
                  <span className="font-medium">{i.title}</span>
                </div>
                <p className="text-muted">{i.detail}</p>
                <p>{i.action}</p>
              </li>
            ))}
          </ul>
        </Section>
      )}

      {seasons && seasons.completeMonths > 0 && (
        <Section title="Temporadas">
          <ul className="grid grid-cols-2 gap-2 text-sm sm:grid-cols-3">
            {seasons.months.map((m) => (
              <li key={m.month} className="flex justify-between gap-2">
                <span>{m.name}</span>
                <span className={cn("tabular-nums", m.kind === "fuerte" && "font-semibold text-paper", m.kind === "flojo" && "text-warn")}>
                  {m.index === null ? "—" : `${m.index.toFixed(0)}${m.kind === "normal" ? "" : ` ${m.kind}`}`}
                </span>
              </li>
            ))}
          </ul>
          {seasons.notes.map((n) => (
            <p key={n} className="text-xs text-muted">
              {n}
            </p>
          ))}
        </Section>
      )}
      </div>
    </div>
  );
}
