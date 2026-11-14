import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { countLabel, periodLabel } from "../lib/format";
import { Select } from "./ui";

/**
 * Elige un mes o un año concreto entre los que tienen ventas. El valor es "" (periodo actual),
 * "2026" (año) o "2026-04" (mes). Sirve para ver el negocio completo cuando la historia viene
 * de otro sistema y el mes en curso casi no tiene datos.
 */
export function PeriodPicker({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const months = useQuery({ queryKey: ["sales-months"], queryFn: () => api.salesMonths(), staleTime: 5 * 60_000 });
  const list = months.data ?? [];
  if (list.length === 0) return null;
  const years = [...new Set(list.map((m) => m.month.slice(0, 4)))];
  return (
    // El ancho va en el contenedor: el selector base ocupa todo el ancho disponible.
    <div className="w-56 shrink-0">
    <Select
      value={value}
      onChange={(e) => onChange(e.target.value)}
      aria-label="Mes o año a consultar"
      className="h-10 text-[13px] font-semibold"
    >
      <option value="">Periodo actual</option>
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
