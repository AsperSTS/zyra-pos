import { money, qty } from "../../lib/format";

interface TopProduct {
  product_id?: string | null;
  name: string;
  total_cents: number;
  qty_milli: number;
}

export function TopProductsList({ products }: { products: TopProduct[] }) {
  const maxCents = Math.max(1, ...products.map((p) => p.total_cents));

  if (products.length === 0) {
    return (
      <div className="py-6 text-center text-xs text-muted">
        Sin productos vendidos en este periodo.
      </div>
    );
  }

  return (
    <div className="divide-y divide-line">
      {products.map((p, idx) => (
        <div key={`${p.product_id || p.name}-${idx}`} className="flex items-center gap-3 py-2.5 text-xs">
          <span className="w-5 font-mono font-bold text-muted">{idx + 1}</span>
          <div className="min-w-0 flex-1">
            <div className="truncate font-semibold">{p.name}</div>
            <div className="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-ink">
              <div
                className="h-full rounded-full bg-lime/60"
                style={{ width: `${Math.max(2, (p.total_cents / maxCents) * 100)}%` }}
              />
            </div>
          </div>
          <div className="text-right">
            <div className="font-bold tabular-nums text-paper">{money(p.total_cents)}</div>
            <div className="text-[10px] text-muted">{qty(p.qty_milli)} u.</div>
          </div>
        </div>
      ))}
    </div>
  );
}
