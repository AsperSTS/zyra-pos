import { RankedBars } from "../../components/charts/RankedBars";
import { money, qty } from "../../lib/format";

interface TopProduct {
  product_id?: string | null;
  name: string;
  total_cents: number;
  qty_milli: number;
}

export function TopProductsList({ products }: { products: TopProduct[] }) {
  return (
    <RankedBars
      empty="Sin productos vendidos en este periodo."
      rows={products.map((p, idx) => ({
        key: `${p.product_id || p.name}-${idx}`,
        name: p.name,
        value: p.total_cents,
        figure: money(p.total_cents),
        detail: `${qty(p.qty_milli)} ${p.qty_milli === 1000 ? "vendido" : "vendidos"}`,
      }))}
    />
  );
}
