import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { RankedBars } from "../../components/charts/RankedBars";
import { money } from "../../lib/format";
import { Loaded, Notice, shortMonth, useMoney } from "./Bits";
import { Section } from "./Overview";

/** Plan: qué se espera de los próximos doce meses. */
export function PlanSection() {
  const fmt = useMoney();
  const query = useQuery({ queryKey: ["analysis", "forecast"], queryFn: () => api.analysisForecast(), placeholderData: keepPreviousData });
  return (
    <Loaded query={query}>
      {(f) => {
        const recent = f.history.slice(-12);
        const expected = f.months.reduce((sum, m) => sum + m.cents, 0);
        const lastYear = recent.reduce((sum, m) => sum + m.cents, 0);
        const change = lastYear > 0 ? ((expected - lastYear) / lastYear) * 100 : null;
        return (
          <>
            {f.months.length > 0 ? (
              <Section
                title="Próximos 12 meses"
                note={f.method ? `Estimación con el método «${f.method}».` : undefined}
                help={
                  <>
                    <p>Las columnas azules son la venta estimada; la línea delgada indica el rango probable.</p>
                    <p>Es una estimación, no un compromiso: supone un comportamiento similar al de años anteriores.</p>
                  </>
                }
              >
                <ColumnChart
                  name="Ventas por mes y estimación"
                  exact={money}
                  average={false}
                  legend={[
                    { kind: "main", text: "Lo vendido" },
                    { kind: "forecast", text: "Estimado, con su rango" },
                  ]}
                  points={[
                    ...recent.map((m) => ({ label: shortMonth(m.label), value: m.cents })),
                    ...f.months.map((m) => ({
                      label: shortMonth(m.label),
                      value: m.cents,
                      tone: "forecast" as const,
                      range: [m.lowCents, m.highCents] as [number, number],
                    })),
                  ]}
                />
                <p className="mt-3 text-[13px]">
                  Venta estimada para los próximos 12 meses: <strong>{fmt(expected)}</strong>
                  {change !== null && ` (${change >= 0 ? "+" : ""}${change.toFixed(0)}% contra los últimos 12).`}
                </p>
              </Section>
            ) : null}
            {f.backtest.length > 0 && (
              <Section
                title="Precisión de cada método"
                note="Cada método se probó con los últimos meses, sin considerar lo ocurrido en ellos."
                help={<p>Se utiliza el método con menor error. Un error de 10% indica que, en promedio, la estimación difiere en una décima parte de lo vendido.</p>}
              >
                <RankedBars
                  empty=""
                  rows={[...f.backtest]
                    .sort((a, b) => a.errorPct - b.errorPct)
                    .map((b) => ({
                      key: b.method,
                      name: b.method,
                      value: b.errorPct,
                      figure: `${b.errorPct.toFixed(0)}% de error`,
                      detail: b.chosen ? "método en uso" : undefined,
                    }))}
                />
              </Section>
            )}
            {f.notes.map((n) => (
              <Notice key={n} lead="Aviso:">
                {n}
              </Notice>
            ))}
          </>
        );
      }}
    </Loaded>
  );
}
