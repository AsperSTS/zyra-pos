import { useEffect } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { countLabel, periodLabel } from "../lib/format";
import { Select } from "./ui";

/**
 * Elige un mes o un año concreto entre los que tienen ventas. El valor es "" (periodo actual),
 * "2026" (año) o "2026-04" (mes). Sirve para ver el negocio completo cuando la historia viene
 * de otro sistema y el mes en curso casi no tiene datos.
 */
export function PeriodPicker({
  value,
  onChange,
  emptyLabel = "Periodo actual",
  withAll = false,
}: {
  value: string;
  onChange: (value: string) => void;
  /** Texto de la opción vacía (el periodo por omisión). */
  emptyLabel?: string;
  /** Agrega «Toda la historia» (valor `todo`). */
  withAll?: boolean;
}) {
  const months = useQuery({ queryKey: ["sales-months"], queryFn: () => api.salesMonths(), staleTime: 5 * 60_000 });
  const list = months.data ?? [];
  // Solo en desarrollo: el recorrido automático elige el periodo con una orden (ver devLog).
  // `ultimo` es el mes más reciente con ventas.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const pick = (event: Event) => {
      const period = (event as CustomEvent<{ period?: string }>).detail?.period;
      if (period === undefined) return;
      onChange(period === "ultimo" ? (months.data ?? []).map((m) => m.month).sort().pop() ?? "" : period);
    };
    window.addEventListener("zyra-dev", pick);
    return () => window.removeEventListener("zyra-dev", pick);
  }, [months.data, onChange]);
  if (list.length === 0) return null;
  const years = [...new Set(list.map((m) => m.month.slice(0, 4)))];
  return (
    // El ancho va en el contenedor: el selector base ocupa todo el ancho disponible.
    <div className="w-44 shrink-0 md:w-56">
    <Select
      value={value}
      onChange={(e) => onChange(e.target.value)}
      aria-label="Mes o año a consultar"
      className="h-10 text-[13px] font-semibold"
    >
      <option value="">{emptyLabel}</option>
      {withAll && <option value="todo">Toda la historia</option>}
      {years.map((year) => (
        <optgroup key={year} label={year}>
          <option value={year}>Todo {year}</option>
          {list
            .filter((m) => m.month.startsWith(year))
            .map((m) => (
              <option key={m.month} value={m.month}>
                {periodLabel(m.month)} · {countLabel(m.tickets, "ticket", "tickets")}
              </option>
            ))}
        </optgroup>
      ))}
    </Select>
    </div>
  );
}
