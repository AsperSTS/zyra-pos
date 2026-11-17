import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { RankedBars } from "../../components/charts/RankedBars";
import { countLabel, money, qty } from "../../lib/format";
import { Loaded, Notice } from "./Bits";
import { Section } from "./Overview";

/** Productos: cuáles dejan más, cuáles se repiten y qué se lleva junto. */
export function ProductsSection({ range }: { range: [number, number] }) {
  const query = useQuery({
    queryKey: ["analysis", "products", range[0], range[1]],
    queryFn: () => api.analysisProducts(range[0], range[1]),
    placeholderData: keepPreviousData,
  });
  return (
    <Loaded query={query}>
      {(p) => (
        <>
          {p.costCoveragePct !== null && p.costCoveragePct < 100 && (
            <Notice tone="warn" lead={`Costo registrado en ${p.costCoveragePct.toFixed(0)}% de las ventas.`}>
              Los productos sin costo no aparecen porque no es posible medir su ganancia.
            </Notice>
          )}
          <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
            <Section
              title="Los que más dejaron"
              note="Ordenados por ganancia: venta menos costo."
              help={<p>Un producto puede venderse mucho y dejar poco. Se listan los quince con mayor ganancia, con su margen.</p>}
            >
              <RankedBars
                empty="Sin productos con costo registrado en este periodo."
                rows={p.topProfit.map((x, i) => ({
                  key: `${x.productId ?? x.name}-${i}`,
                  name: x.name,
                  value: x.profitCents,
                  figure: money(x.profitCents),
                  detail: `${x.marginPct === null ? "" : `${x.marginPct.toFixed(0)}% de margen · `}${qty(x.qtyMilli)} vendidos`,
                }))}
              />
            </Section>
            <Section title="Tipos de producto" note="Ganancia por categoría.">
              <RankedBars
                empty="Sin categorías con costo registrado."
                rows={p.categories.map((c) => ({
                  key: c.category,
                  name: c.category,
                  value: c.profitCents,
                  figure: money(c.profitCents),
                  detail: c.marginPct === null ? undefined : `${c.marginPct.toFixed(0)}% de margen`,
                }))}
              />
            </Section>
          </div>
          <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
            <Section
              title="Los que más se repiten"
              note="Número de ventas en que aparece cada producto."
              help={<p>Son los productos de compra más frecuente. «Cada N días» indica la frecuencia promedio de venta dentro del periodo.</p>}
            >
              <RankedBars
                empty="Sin ventas en este periodo."
                rows={p.repeats.map((x, i) => ({
                  key: `${x.productId ?? x.name}-${i}`,
                  name: x.name,
                  value: x.tickets,
                  figure: countLabel(x.tickets, "venta", "ventas"),
                  detail: x.everyDays === null ? undefined : `cada ${x.everyDays < 2 ? "día" : `${x.everyDays.toFixed(0)} días`}`,
                }))}
              />
            </Section>
            <Section
              title="Lo que se compra junto"
              note="Productos que van en el mismo ticket."
              help={<p>Cuando dos productos se compran juntos con frecuencia, conviene exhibirlos cerca u ofrecerlos en conjunto. El porcentaje se calcula sobre las ventas del producto menos vendido de la pareja.</p>}
            >
              <RankedBars
                empty="Aún no hay parejas que se repitan al menos 3 veces."
                rows={p.pairs.map((x) => ({
                  key: `${x.first}-${x.second}`,
                  name: `${x.first} + ${x.second}`,
                  value: x.together,
                  figure: countLabel(x.together, "vez", "veces"),
                  detail: `${x.shareOfRarerPct.toFixed(0)}% de las ventas del menos vendido`,
                }))}
              />
            </Section>
          </div>
        </>
      )}
    </Loaded>
  );
}
