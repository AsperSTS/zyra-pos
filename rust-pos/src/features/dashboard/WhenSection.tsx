import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { SalesAnalysis } from "../../bindings/SalesAnalysis";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { Heatmap } from "../../components/charts/Heatmap";
import { RankedBars } from "../../components/charts/RankedBars";
import { countLabel, dayLabel, money } from "../../lib/format";
import { Loaded, Notice } from "./Bits";
import { Section } from "./Overview";

const SHORT = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];

function PayDaysCard({ a }: { a: SalesAnalysis }) {
  const q = a.payDays;
  if (!q) return null;
  const diff = q.diffPct;
  const reading =
    diff === null
      ? "Aún no hay datos para comparar."
      : Math.abs(diff) < 5
        ? "Se vende casi igual en día de quincena que en los demás."
        : diff > 0
          ? `En día de quincena se vende ${diff.toFixed(0)}% más que en un día normal.`
          : `En día de quincena se vende ${Math.abs(diff).toFixed(0)}% menos que en un día normal.`;
  return (
    <Section
      title="¿Se vende más en la quincena?"
      note="Promedio de un día con ventas"
      help={<p>Se consideran días de quincena el 14, 15 y 16, y del 29 al 2, cuando se concentran los pagos. Útil para planear existencias y personal.</p>}
    >
      <RankedBars
        empty="Sin ventas en este periodo."
        rows={[
          // La quincena es lo que se pregunta; los demás días son la referencia (gris).
          // Verde si en quincena se vende más; rojo si menos.
          { key: "pay", name: "Días de quincena", value: q.payAvgCents, figure: money(q.payAvgCents), detail: countLabel(q.payDays, "día", "días"), tone: q.payAvgCents >= q.otherAvgCents ? "good" : "bad" },
          { key: "other", name: "Los demás días", value: q.otherAvgCents, figure: money(q.otherAvgCents), detail: countLabel(q.otherDays, "día", "días"), tone: "neutral" },
        ]}
      />
      <p className="mt-3 text-[13px]">{reading}</p>
    </Section>
  );
}

/** Cuándo se vende: día de la semana, hora, quincena y mejores días. */
export function WhenSection({ range }: { range: [number, number] }) {
  const query = useQuery({
    queryKey: ["analysis", "sales", range[0], range[1]],
    queryFn: () => api.analysisSales(range[0], range[1]),
    placeholderData: keepPreviousData,
  });
  return (
    <Loaded query={query}>
      {(a) => {
        const best = [...a.weekdays].sort((x, y) => y.avgCents - x.avgCents)[0];
        return (
          <>
            <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
              <div className="space-y-4">
              <Section
                title="Promedio por día de la semana"
                note={best && best.avgCents > 0 ? `El día más fuerte es el ${best.name.toLowerCase()}` : undefined}
                help={<p>Promedio de los días con ventas. La columna más alta muestra su cifra; seleccione otra para ver la suya.</p>}
              >
                <ColumnChart
                  name="Promedio por día de la semana"
                  exact={money}
                  average={false}
                  points={a.weekdays.map((d, i) => ({ label: SHORT[i] ?? d.name, value: d.avgCents }))}
                />
              </Section>
                <PayDaysCard a={a} />
              </div>
              <div className="space-y-4">
              <Section
                title="Horas y días"
                note="Más oscuro, más venta"
                help={<p>Cuanto más oscuro el cuadro, mayor la venta. Útil para asignar personal en caja según la hora.</p>}
              >
                <Heatmap heat={a.heat} exact={money} />
              </Section>
              <Section title="Los mejores días" note="Los diez con más venta del periodo">
                <RankedBars
                  empty="Sin ventas en este periodo."
                  rows={a.bestDays.map((d) => ({
                    key: d.date,
                    name: `${d.weekday} ${dayLabel(d.date)} ${d.date.slice(0, 4)}`,
                    value: d.cents,
                    figure: money(d.cents),
                    detail: countLabel(d.tickets, "venta", "ventas"),
                  }))}
                />
              </Section>
              </div>
            </div>
            {a.bestDays.length > 0 && (
              <Notice lead="Surtido:">los días fuertes suelen repetirse cada año. Surta con anticipación.</Notice>
            )}
          </>
        );
      }}
    </Loaded>
  );
}
