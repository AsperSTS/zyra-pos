import { useMemo } from "react";
import { ColumnChart, type ColumnPoint } from "../../components/charts/ColumnChart";
import { dayAxisLabels, money, periodLabel } from "../../lib/format";

interface DayData {
  day: string;
  total_cents: number;
  count: number;
}

/** Con más días que estos, una columna por día ya no se distingue: se agrupa por mes. */
const MAX_DAYS = 62;

/** Ventas del rango elegido: por día o, en rangos largos, por mes. */
export function SalesChartSvg({ data }: { data: DayData[] }) {
  const { points, name } = useMemo(() => {
    const days = data ?? [];
    if (days.length <= MAX_DAYS) {
      const labels = dayAxisLabels(days.map((d) => d.day));
      const byDay: ColumnPoint[] = days.map((d, i) => ({ label: labels[i] ?? d.day, value: d.total_cents }));
      return { points: byDay, name: "Ventas por día" };
    }
    const months = new Map<string, number>();
    for (const d of days) {
      const month = d.day.slice(0, 7);
      months.set(month, (months.get(month) ?? 0) + d.total_cents);
    }
    const byMonth: ColumnPoint[] = [...months].map(([month, value]) => ({ label: periodLabel(month), value }));
    return { points: byMonth, name: "Ventas por mes" };
  }, [data]);

  return <ColumnChart points={points} name={name} exact={money} />;
}
