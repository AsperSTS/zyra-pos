import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { RankedBars } from "../../components/charts/RankedBars";
import { countLabel, money, qty } from "../../lib/format";
import { Loaded, Notice, dataUntil } from "./Bits";
import { Section } from "./Overview";

/** «hace 8 meses», «hace 1 año», «nunca se ha vendido». */
function since(days: number | null): string {
  if (days === null) return "sin ventas registradas";
  if (days >= 365) return `sin venderse hace ${Math.floor(days / 365)} ${days >= 730 ? "años" : "año"}`;
  return `sin venderse hace ${Math.floor(days / 30)} meses`;
}

/** Inventario: dinero parado por antigüedad y qué pedir primero. */
export function StockSection() {
  const query = useQuery({ queryKey: ["analysis", "stock"], queryFn: () => api.analysisStock(), placeholderData: keepPreviousData });
  return (
    <Loaded query={query}>
      {(s) => (
        <>
          <p className="text-xs text-muted">{dataUntil(s.asOf)}</p>
          <Section
            title="Dinero parado por antigüedad"
            note="A costo, según el tiempo sin venderse"
            help={
              <p>
                El tiempo se cuenta desde la última venta de cada producto. La mercancía con más de seis meses sin venderse es capital inmovilizado.
                Los productos sin costo registrado no suman.
              </p>
            }
          >
            <RankedBars
              empty="Sin existencias."
              // El color sigue a la antigüedad: verde lo que se mueve, gris lo que se frena y amarillo
              // lo que lleva más de seis meses parado (los dos últimos grupos).
              rows={s.buckets.map((b, i) => ({
                key: b.label,
                name: b.label,
                value: b.cents,
                figure: money(b.cents),
                detail: countLabel(b.products, "producto", "productos"),
                tone: i === 0 ? "good" : i >= s.buckets.length - 2 ? "warn" : "neutral",
              }))}
            />
            {s.parkedTotalCents > 0 && (
              <div className="mt-3">
                <Notice tone="warn" lead={`${money(s.parkedTotalCents)} parados más de seis meses.`}>
                  {s.uncostedProducts > 0 && `${countLabel(s.uncostedProducts, "producto sin costo no se valuó", "productos sin costo no se valuaron")}.`}
                </Notice>
              </div>
            )}
          </Section>
          <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
            <Section title="Mercancía que no se mueve" note="Más de seis meses sin venderse">
              <RankedBars
                tone="warn"
                empty="No hay mercancía parada."
                rows={s.parked.map((p) => ({
                  key: p.productId,
                  name: p.name,
                  value: p.valueCents,
                  figure: money(p.valueCents),
                  detail: `${qty(p.stockMilli)} ${p.unit} · ${since(p.daysSinceSale)}`,
                }))}
              />
            </Section>
            <Section
              title="Para reponer primero"
              note="Lo que se agota primero va arriba"
              help={<p>Se calcula la salida diaria de los últimos tres meses. Se incluye el producto cuando la existencia alcanza para menos de dos semanas, y se sugiere pedir lo necesario para un mes.</p>}
            >
              {/* Sin barras: casi todo está en cero y el largo no distinguía nada. Lo útil es qué y cuánto pedir. */}
              <RankedBars
                bars={false}
                empty="Sin urgencias: los productos con venta tienen existencia para más de dos semanas."
                rows={s.reorder.map((r) => ({
                  key: r.productId,
                  name: r.name,
                  value: Math.max(0.5, 14 - (r.coverDays ?? 0)),
                  figure: r.suggestedMilli > 0 ? `Pedir ${qty(r.suggestedMilli)}` : "Revisar",
                  detail:
                    r.stockMilli <= 0
                      ? "Sin existencia"
                      : `Quedan ${qty(r.stockMilli)} ${r.unit}${r.coverDays === null ? "" : ` · ${r.coverDays < 1 ? "menos de 1 día" : `${r.coverDays.toFixed(0)} días`}`}`,
                }))}
              />
            </Section>
          </div>
        </>
      )}
    </Loaded>
  );
}
