import { useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { DashboardData } from "../../bindings/DashboardData";
import type { Insight } from "../../bindings/Insight";
import type { SeasonProfile } from "../../bindings/SeasonProfile";
import { Badge, Card, Spinner, cn } from "../../components/ui";
import { usePhone } from "../../lib/usePhone";
import { periodBounds, severityLabel } from "../../lib/format";
import { PeriodPicker } from "../../components/PeriodPicker";
import { Overview, Seasons, Section } from "./Overview";
import { Skeleton, StatSkeletons } from "../../components/Skeleton";

type Period = "hoy" | "semana" | "mes" | "anio";

const PERIODS: { id: Period; label: string; previous: string }[] = [
  { id: "hoy", label: "Hoy", previous: "ayer a la misma hora" },
  { id: "semana", label: "Semana", previous: "la semana pasada, mismo tramo" },
  { id: "mes", label: "Mes", previous: "el mes pasado, mismo tramo" },
  { id: "anio", label: "Año", previous: "el año pasado, mismo tramo" },
];

const SEVERITY_TONE = { urgente: "danger", atencion: "warn", info: "info", bueno: "lime" } as const;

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

  const phone = usePhone();
  const periodControls = (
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
                  !picked && period === p.id
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-line bg-card text-muted hover:text-paper",
                )}
              >
                {p.label}
              </button>
            ))}
    </>
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-3 pt-3 md:px-6 md:pb-4 md:pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Panel</h1>
            <p className="flex items-center gap-1.5 text-xs text-muted">
              Cómo va el negocio comparado con {label}.
              {dashboard.isFetching && data && <Spinner className="h-3 w-3" />}
            </p>
          </div>
          {!phone && (
            <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Periodo">
              {periodControls}
            </div>
          )}
        </div>
      </div>

      <div className="flex-1 space-y-4 overflow-y-auto overflow-x-hidden px-4 py-4 md:px-6">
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
          {/* Al cambiar de periodo se queda lo anterior a la vista, atenuado, sin saltos. */}
          <div className={cn("space-y-4", dashboard.isPlaceholderData && "opacity-60")}>
            <Overview data={data} kind={shownPeriod} against={label} />
          </div>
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

      {seasons && seasons.completeMonths > 0 && <Seasons seasons={seasons} />}
      </div>
      {phone && (
        <div role="group" aria-label="Periodo" className="no-scrollbar flex items-center gap-1.5 overflow-x-auto border-t border-line bg-surface px-4 py-2">
          {periodControls}
        </div>
      )}
    </div>
  );
}
