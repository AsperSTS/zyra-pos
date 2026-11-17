import { periodBounds, periodLabel } from "../../lib/format";

/**
 * Rango de un análisis. `""` = los últimos 12 meses con ventas, `"todo"` = toda la historia,
 * `"2026"` un año y `"2026-04"` un mes. Termina en el último mes con ventas, no en hoy:
 * una historia importada no llega al mes en curso.
 */
export function rangeFor(key: string, months: { month: string }[]): [number, number] | null {
  const list = months.map((m) => m.month).sort();
  const last = list[list.length - 1];
  if (!last) return null;
  const end = periodBounds(last)[1] + 1;
  if (key === "todo") return [0, end];
  if (key === "") {
    const [year, month] = last.split("-").map(Number);
    const from = new Date((year ?? 0), (month ?? 1) - 12, 1);
    return [from.getTime(), end];
  }
  const [from, to] = periodBounds(key);
  return [from, to + 1];
}

export const rangeLabel = (key: string) => (key === "" ? "los últimos 12 meses" : key === "todo" ? "toda la historia" : periodLabel(key));
