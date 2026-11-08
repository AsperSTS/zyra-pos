import { useCallback, useEffect, useState } from "react";
import { api } from "../../api";
import type { DashboardData } from "../../bindings/DashboardData";
import type { Insight } from "../../bindings/Insight";
import type { Metric } from "../../bindings/Metric";
import type { SeasonProfile } from "../../bindings/SeasonProfile";
import { Badge, Card, Empty, Spinner, Stat, cn } from "../../components/ui";
import { money } from "../../lib/format";
import { SeriesBars } from "./SeriesBars";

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
      <h3 className="text-sm font-semibold">{title}</h3>
      {children}
    </Card>
  );
}

export function DashboardScreen() {
  const [period, setPeriod] = useState<Period>("hoy");
  const [data, setData] = useState<DashboardData | null>(null);
  const [insights, setInsights] = useState<Insight[]>([]);
  const [seasons, setSeasons] = useState<SeasonProfile | null>(null);
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    try {
      setData(await api.dashboard(period));
      setError("");
    } catch (err) {
      setError(String(err));
    }
  }, [period]);

  useEffect(() => {
    void load();
  }, [load]);

  // Insights y temporadas requieren permiso propio: si falta, simplemente no se muestran.
  useEffect(() => {
    void api.insights(30).then(setInsights).catch(() => setInsights([]));
    void api.seasons().then(setSeasons).catch(() => setSeasons(null));
  }, []);

  const label = PERIODS.find((p) => p.id === period)?.previous ?? "";

  return (
    <div className="space-y-4">
      <div className="flex gap-2" role="tablist" aria-label="Periodo">
        {PERIODS.map((p) => (
          <button
            key={p.id}
            role="tab"
            aria-selected={period === p.id}
            onClick={() => setPeriod(p.id)}
            className={cn(
              "min-h-12 rounded-xl border px-4 text-sm font-medium",
              period === p.id ? "border-lime bg-lime/10 text-lime" : "border-line text-muted",
            )}
          >
            {p.label}
          </button>
        ))}
      </div>

      {error && <p className="text-sm text-danger">{error}</p>}
      {!data && !error && <Spinner />}
      {data && (
        <>
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Stat label="Ventas" value={money(data.revenue.value)} hint={trend(data.revenue, label)} tone="lime" />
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
                      <span className="capitalize">{p.method}</span>
                      <span className="tabular-nums">{money(p.totalCents)}</span>
                    </li>
                  ))}
                </ul>
              </Section>
            </div>
          )}
          {data.alerts.map((a) => (
            <Card key={a.key} className="p-4 text-sm">
              <Badge tone="warn">{a.title}</Badge> <span className="text-muted">{a.detail}</span>
            </Card>
          ))}
        </>
      )}

      {insights.length > 0 && (
        <Section title="Lo que conviene atender (últimos 30 días)">
          <ul className="space-y-3">
            {insights.map((i) => (
              <li key={i.title} className="space-y-1 text-sm">
                <div className="flex items-start gap-2">
                  <Badge tone={SEVERITY_TONE[i.severity as keyof typeof SEVERITY_TONE] ?? "muted"}>{i.severity}</Badge>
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
                <span className={cn("tabular-nums", m.kind === "fuerte" && "text-lime", m.kind === "flojo" && "text-warn")}>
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
  );
}
