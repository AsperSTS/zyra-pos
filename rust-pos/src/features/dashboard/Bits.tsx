import type { ReactNode } from "react";
import type { UseQueryResult } from "@tanstack/react-query";
import { Info, TriangleAlert } from "lucide-react";
import { Button, Card, cn } from "../../components/ui";
import { Skeleton } from "../../components/Skeleton";
import { moneyCompact } from "../../components/charts/scale";
import { money } from "../../lib/format";
import { usePhone } from "../../lib/usePhone";

/** Dinero para cifras en una fila: completo en escritorio, compacto en teléfono. */
export function useMoney(): (cents: number) => string {
  return usePhone() ? moneyCompact : money;
}

/** «Abr 2026» → «Abr 26»: cabe bajo una columna. */
export const shortMonth = (label: string) => label.replace(/ (\d{2})(\d{2})$/, " $2");

/**
 * Pinta lo que devuelve una consulta de análisis: esqueleto al cargar, error con reintento,
 * y al cambiar de rango deja lo anterior atenuado en vez de saltar.
 */
export function Loaded<T>({ query, children }: { query: UseQueryResult<T>; children: (data: T) => ReactNode }) {
  if (query.data === undefined) {
    if (query.error) {
      return (
        <Card className="space-y-3 border-danger/30 bg-danger/10 p-4 text-sm" >
          <p role="alert" className="font-semibold text-danger">
            No se pudo calcular este análisis
          </p>
          <p className="text-xs text-danger">{String(query.error)}</p>
          <Button size="sm" variant="secondary" onClick={() => void query.refetch()}>
            Reintentar
          </Button>
        </Card>
      );
    }
    return (
      <div className="space-y-4" aria-busy="true" aria-label="Calculando">
        <Skeleton className="h-48 rounded-2xl" />
        <Skeleton className="h-48 rounded-2xl" />
      </div>
    );
  }
  return <div className={cn("space-y-4 transition-opacity", query.isPlaceholderData && "opacity-60")}>{children(query.data)}</div>;
}

/** Aviso con lo seguro y lo que hay que vigilar, en palabras llanas. */
export function Notice({ lead, children, tone = "info" }: { lead: string; children: ReactNode; tone?: "info" | "warn" }) {
  const Icon = tone === "warn" ? TriangleAlert : Info;
  return (
    <div className={cn("flex gap-2.5 rounded-xl border px-3.5 py-3 text-[13px] leading-relaxed", tone === "warn" ? "border-warn/30 bg-warn/10" : "border-line bg-card")}>
      <Icon size={16} className={cn("mt-0.5 shrink-0", tone === "warn" ? "text-warn" : "text-muted")} aria-hidden="true" />
      <p className="min-w-0">
        <strong>{lead}</strong> {children}
      </p>
    </div>
  );
}

/** «Datos hasta el 9 de abril de 2026». */
export function dataUntil(ms: number | null): string {
  if (ms === null) return "Todavía no hay ventas";
  return `Datos hasta el ${new Date(ms).toLocaleDateString("es-MX", { day: "numeric", month: "long", year: "numeric" })}`;
}
