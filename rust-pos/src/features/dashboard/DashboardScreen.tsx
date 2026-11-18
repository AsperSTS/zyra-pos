import { useEffect, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { DashboardData } from "../../bindings/DashboardData";
import type { Insight } from "../../bindings/Insight";
import type { SeasonProfile } from "../../bindings/SeasonProfile";
import { Badge, Card, Spinner, cn } from "../../components/ui";
import { usePhone } from "../../lib/usePhone";
import { periodBounds, periodLabel } from "../../lib/format";
import { PeriodPicker } from "../../components/PeriodPicker";
import { FilterChips, ScreenHeader } from "../../components/ScreenHeader";
import { Overview, Section } from "./Overview";
import { severityLabel } from "../../lib/format";
import { FinanceSection } from "./FinanceSection";
import { GoalSection } from "./GoalSection";
import { PlanSection } from "./PlanSection";
import { ProductsSection } from "./ProductsSection";
import { StockSection } from "./StockSection";
import { WhenSection } from "./WhenSection";
import { rangeFor, rangeLabel } from "./range";
import { Skeleton, StatSkeletons } from "../../components/Skeleton";

type Period = "hoy" | "semana" | "mes" | "anio";
type Tab = "resumen" | "metas" | "cuando" | "finanzas" | "productos" | "inventario" | "plan";

const SEVERITY_TONE = { urgente: "danger", atencion: "warn", info: "info", bueno: "lime" } as const;

const PERIODS: { id: Period; label: string; previous: string }[] = [
  { id: "hoy", label: "Hoy", previous: "ayer a la misma hora" },
  { id: "semana", label: "Semana", previous: "la semana pasada, mismo tramo" },
  { id: "mes", label: "Mes", previous: "el mes pasado, mismo tramo" },
  { id: "anio", label: "Año", previous: "el año pasado, mismo tramo" },
];

/** Las preguntas del dueño, una por pantalla. `range` = usa el selector de mes o año. */
const TABS: { id: Tab; label: string; asks: string; range: boolean }[] = [
  { id: "resumen", label: "Resumen", asks: "Cómo va el negocio", range: false },
  { id: "metas", label: "Metas", asks: "¿Se cumplió la meta? ¿Crece el negocio?", range: true },
  { id: "cuando", label: "Cuándo", asks: "¿Cuándo se vende más?", range: true },
  { id: "finanzas", label: "Finanzas", asks: "¿Cuánto deja la tienda realmente?", range: true },
  { id: "productos", label: "Productos", asks: "¿Qué productos mueven el negocio?", range: true },
  { id: "inventario", label: "Inventario", asks: "¿Qué reponer y qué está inmovilizado?", range: false },
  { id: "plan", label: "Plan", asks: "¿Qué se espera para los próximos meses?", range: false },
];

export function DashboardScreen() {
  const [tab, setTab] = useState<Tab>("resumen");
  const [period, setPeriod] = useState<Period>("hoy");
  // Mes ("2026-04") o año ("2026") elegido en la lista; vacío = hasta ahora.
  const [picked, setPicked] = useState("");
  // Rango de los análisis: vacío = últimos 12 meses con ventas; "todo" = toda la historia.
  const [range, setRange] = useState("");

  // Solo en desarrollo: el recorrido automático elige la pantalla con una orden (ver devLog).
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const go = (event: Event) => {
      const next = (event as CustomEvent<{ section?: string }>).detail?.section;
      if (next && TABS.some((t) => t.id === next)) setTab(next as Tab);
    };
    window.addEventListener("zyra-dev", go);
    return () => window.removeEventListener("zyra-dev", go);
  }, []);

  // Un mes se ve como "Mes" y un año como "Año", anclados al último instante de ese periodo.
  const shownPeriod: Period = picked ? (picked.includes("-") ? "mes" : "anio") : period;
  const anchor = picked ? periodBounds(picked)[1] : null;
  // Caché por periodo: volver al Panel o a un periodo ya visto se pinta al instante y se
  // actualiza en segundo plano; mientras llega otro periodo se queda el anterior a la vista.
  const dashboard = useQuery({
    queryKey: ["dashboard", shownPeriod, picked],
    queryFn: () => api.dashboard(shownPeriod, anchor),
    placeholderData: keepPreviousData,
    enabled: tab === "resumen",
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
    enabled: tab === "metas",
  });
  const months = useQuery({ queryKey: ["sales-months"], queryFn: () => api.salesMonths(), staleTime: 5 * 60_000 });
  const data: DashboardData | undefined = dashboard.data;
  const error = dashboard.error ? String(dashboard.error) : "";
  const insights: Insight[] = insightsQuery.data ?? [];
  const seasons: SeasonProfile | null = seasonsQuery.data ?? null;
  const bounds = rangeFor(range, months.data ?? []);
  const lastMonth = (months.data ?? []).map((m) => m.month).sort().pop() ?? "";

  const label = picked
    ? picked.includes("-")
      ? "el mes anterior"
      : "el año anterior"
    : (PERIODS.find((p) => p.id === period)?.previous ?? "");

  // Qué es el eje de «Ventas por …»: «Abril 2026» bajo 1…30, «Hora del día» bajo 0…23.
  const now = new Date();
  const axis = picked
    ? periodLabel(picked)
    : period === "hoy"
      ? "Hora del día"
      : period === "semana"
        ? "Últimos 7 días"
        : period === "mes"
          ? periodLabel(`${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`)
          : String(now.getFullYear());

  const phone = usePhone();
  const current = TABS.find((t) => t.id === tab) ?? TABS[0]!;
  const periodControls =
    tab === "resumen" ? (
      <>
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
              "min-h-10 shrink-0 rounded-lg border px-3 text-[13px] font-semibold transition-colors",
              !picked && period === p.id ? "border-paper bg-paper text-ink" : "border-control-line bg-surface text-muted hover:text-paper",
            )}
          >
            {p.label}
          </button>
        ))}
      </>
    ) : current.range ? (
      <PeriodPicker value={range} onChange={setRange} emptyLabel="Últimos 12 meses" withAll />
    ) : null;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <ScreenHeader
        title="Panel"
        subtitle={
          <>
            {tab === "resumen" ? `Cómo va el negocio comparado con ${label}.` : `${current.asks}${current.range ? ` · ${rangeLabel(range)}` : ""}`}
            {dashboard.isFetching && data && tab === "resumen" && <Spinner className="h-3 w-3" />}
          </>
        }
        actions={
          !phone &&
          periodControls && (
            <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Periodo">
              {periodControls}
            </div>
          )
        }
      >
        <FilterChips tabs label="Secciones del panel" value={tab} onChange={setTab} className="mt-2" items={TABS.map(({ id, label: text }) => ({ id, label: text }))} />
      </ScreenHeader>

      <div className="flex-1 space-y-4 overflow-y-auto overflow-x-hidden px-4 py-4 md:px-6">
        {tab === "resumen" && (
          <>
            {error && (
              <p role="alert" className="text-sm text-danger">
                No se pudo cargar el panel: {error}
              </p>
            )}
            {!data && !error && (
              <div className="space-y-4" aria-busy="true" aria-label="Cargando panel">
                <StatSkeletons />
                <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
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
                {/* Al cambiar de periodo se queda lo anterior a la vista, atenuado, sin saltos. */}
                <div className={cn("space-y-4", dashboard.isPlaceholderData && "opacity-60")}>
                  <Overview data={data} kind={shownPeriod} against={label} axis={axis} onViewLast={lastMonth && picked !== lastMonth ? () => setPicked(lastMonth) : undefined} />
                </div>
              </>
            )}
            {insights.length > 0 && (
              <Section title="Lo que conviene atender" note="Últimos 30 días">
                {/* Qué pasa y qué hacer, primero; el detalle (qué productos) va recortado a dos líneas. */}
                <ul className="divide-y divide-line-soft">
                  {insights.map((i) => (
                    <li key={i.title} className="space-y-1 py-2.5 text-[13px] first:pt-0 last:pb-0">
                      <div className="flex items-start gap-2">
                        <Badge tone={SEVERITY_TONE[i.severity as keyof typeof SEVERITY_TONE] ?? "muted"}>{severityLabel(i.severity)}</Badge>
                        <span className="font-semibold">{i.title}</span>
                      </div>
                      <p>{i.action}</p>
                      <p className="line-clamp-2 text-xs text-muted">{i.detail}</p>
                    </li>
                  ))}
                </ul>
              </Section>
            )}
          </>
        )}
        {tab === "inventario" && <StockSection />}
        {tab === "plan" && <PlanSection />}
        {current.range && !bounds && months.isSuccess && (
          <p className="py-10 text-center text-sm text-muted">Todavía no hay ventas que analizar.</p>
        )}
        {bounds && tab === "metas" && <GoalSection range={bounds} seasons={seasons} />}
        {bounds && tab === "cuando" && <WhenSection range={bounds} />}
        {bounds && tab === "finanzas" && <FinanceSection range={bounds} />}
        {bounds && tab === "productos" && <ProductsSection range={bounds} />}
      </div>
      {phone && periodControls && (
        <div role="group" aria-label="Periodo" className="no-scrollbar flex items-center gap-1.5 overflow-x-auto border-t border-line bg-surface px-4 py-2">
          {periodControls}
        </div>
      )}
    </div>
  );
}
