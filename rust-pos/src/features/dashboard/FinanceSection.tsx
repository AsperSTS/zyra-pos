import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { FinanceAnalysis } from "../../bindings/FinanceAnalysis";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { RankedBars } from "../../components/charts/RankedBars";
import { Waterfall } from "../../components/charts/Waterfall";
import { countLabel, money } from "../../lib/format";
import { Loaded, Notice, shortMonth } from "./Bits";
import { Section } from "./Overview";

function Cascade({ f }: { f: FinanceAnalysis }) {
  const w = f.waterfall;
  return (
    <Section
      title="De la venta al resultado"
      note="Ventas, menos costo y gastos"
      help={
        <>
          <p>Todas las barras usan la misma escala. Verde: lo que queda. Gris: lo que se resta. Gris claro: lo vendido sin costo registrado. Rojo: pérdida.</p>
          <p>Solo se resta el costo de los productos que lo tienen registrado. Las ventas sin costo registrado se muestran aparte: no representan ganancia ni pérdida, sino una parte sin medir.</p>
        </>
      }
    >
      <Waterfall
        format={money}
        steps={[
          { label: "Ventas netas", value: w.netSalesCents, kind: "total", note: w.refundsCents > 0 ? `Descontadas las devoluciones (${money(w.refundsCents)})` : undefined },
          ...(w.unknownCostSalesCents > 0
            ? [{ label: "Sin costo registrado", value: w.unknownCostSalesCents, kind: "unknown" as const, note: "Ganancia no medible" }]
            : []),
          { label: "Costo de la mercancía", value: w.costCents, kind: "down", note: "Solo productos con costo registrado" },
          { label: "Utilidad", value: w.profitCents, kind: "total" },
          { label: "Gastos de la tienda", value: w.expensesCents, kind: "down", note: w.expensesCents === 0 ? "Sin gastos registrados" : undefined },
          { label: "Resultado", value: w.resultCents, kind: "total" },
        ]}
      />
    </Section>
  );
}

function Breakeven({ f }: { f: FinanceAnalysis }) {
  if (f.breakevenCents === null || f.monthlyExpensesCents === 0) {
    return (
      <Section title="Punto de equilibrio" note="Venta mensual que cubre los gastos">
        <p className="text-[13px] text-muted">
          {f.monthlyExpensesCents === 0 ? "No hay gastos registrados en este periodo. Regístrelos en Caja para calcularlo." : "Se requiere un margen conocido para calcularlo."}
        </p>
      </Section>
    );
  }
  const enough = f.monthlySalesCents >= f.breakevenCents;
  return (
    <Section
      title="Punto de equilibrio"
      note="Venta mensual que cubre los gastos"
      help={<p>Se divide el gasto mensual entre el margen. Con ventas menores a esa cifra, los gastos superan la utilidad.</p>}
    >
      <RankedBars
        empty=""
        rows={[
          // Lo que se vende en verde si alcanza y en rojo si no; lo necesario es la referencia (gris).
          { key: "now", name: "Venta mensual promedio", value: f.monthlySalesCents, figure: money(f.monthlySalesCents), tone: enough ? "good" : "bad" },
          { key: "eq", name: "Venta mensual necesaria", value: f.breakevenCents, figure: money(f.breakevenCents), detail: `Gastos: ${money(f.monthlyExpensesCents)} al mes`, tone: "neutral" },
        ]}
      />
      <p className="mt-3 text-[13px]">
        {enough ? "La venta actual cubre los gastos." : "La utilidad registrada no alcanza a cubrir los gastos."}
        {f.marginPct !== null && ` Margen: ${f.marginPct.toFixed(0)}%.`}
      </p>
    </Section>
  );
}

/** Finanzas: cascada, gastos, punto de equilibrio y faltantes de caja. */
export function FinanceSection({ range }: { range: [number, number] }) {
  const query = useQuery({
    queryKey: ["analysis", "finance", range[0], range[1]],
    queryFn: () => api.analysisFinance(range[0], range[1]),
    placeholderData: keepPreviousData,
  });
  return (
    <Loaded query={query}>
      {(f) => {
        const coverage = f.waterfall.costCoveragePct;
        return (
          <>
            {coverage !== null && coverage < 100 && (
              <Notice tone="warn" lead={`Costo registrado en ${coverage.toFixed(0)}% de las ventas.`}>
                La utilidad cubre solo esa parte.
              </Notice>
            )}
            <Cascade f={f} />
            <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
              <Breakeven f={f} />
              <Section title="Gastos de la tienda" note="Por categoría">
                <RankedBars
                  tone="neutral"
                  empty="Sin gastos registrados en este periodo."
                  rows={f.expenses.map((e) => ({ key: e.category, name: e.category, value: e.cents, figure: money(e.cents) }))}
                />
              </Section>
            </div>
            <Section
              title="Faltantes al cerrar caja"
              note="Por mes, en los cierres con conteo"
              help={
                <p>
                  Solo se incluyen los cierres con conteo. Un cierre sin conteo no permite medir faltantes, y el historial importado de Eleventa no incluye los suyos.
                </p>
              }
            >
              <ColumnChart
                name="Faltante por mes"
                exact={money}
                average={false}
                empty="Sin cierres con conteo en este periodo."
                points={f.shortfalls.map((s) => ({ label: shortMonth(s.label), value: s.shortfallCents }))}
              />
              {f.uncountedCloses > 0 && (
                <p className="mt-2 text-xs text-muted">{countLabel(f.uncountedCloses, "cierre sin conteo", "cierres sin conteo")} no se {f.uncountedCloses === 1 ? "incluye" : "incluyen"}.</p>
              )}
            </Section>
          </>
        );
      }}
    </Loaded>
  );
}
