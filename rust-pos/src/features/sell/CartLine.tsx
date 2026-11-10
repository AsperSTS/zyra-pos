import { Minus, Plus, Trash2 } from "lucide-react";
import type { QuoteLineResult } from "../../api";
import { money, qty } from "../../lib/format";
import { Card } from "../../components/ui";
import type { CartItem } from "./useCarts";

/** Un renglón del carrito: nombre, precio vigente, promoción, cantidad y total de la línea. */
export function CartLine({
  item,
  quote,
  onQty,
  onRemove,
}: {
  item: CartItem;
  quote: QuoteLineResult | undefined;
  onQty: (milli: number) => void;
  onRemove: () => void;
}) {
  const { product, qtyMilli } = item;
  // Los productos por peso o volumen suben de a medio; los de pieza, de a uno.
  const step = product.unit !== "PIEZA" && product.unit !== "PZA" ? 500 : 1000;
  const lineTotal = quote?.netCents ?? quote?.subtotalCents ?? product.price_cents;
  const stepButton =
    "grid h-8 w-8 place-items-center rounded-lg border border-line bg-surface text-paper hover:bg-line-soft";

  return (
    <Card className="p-3">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-semibold text-paper">{product.name}</div>
          <div className="flex flex-wrap items-center gap-2 text-xs tabular-nums text-muted">
            <span>
              {money(quote?.unitPriceCents ?? product.price_cents)} /{product.unit}
            </span>
            {quote?.promoName && (
              <span className="rounded bg-lime/15 px-1.5 py-0.5 text-[10px] font-bold text-lime">
                {quote.promoName} (-{money(quote.discountCents)})
              </span>
            )}
          </div>
        </div>
        <div className="flex items-center gap-2">
          <button type="button" aria-label={`Quitar uno de ${product.name}`} onClick={() => onQty(qtyMilli - step)} className={stepButton}>
            <Minus size={14} />
          </button>
          <span className="min-w-12 text-center text-xs font-bold tabular-nums">
            {qty(qtyMilli)} {product.unit}
          </span>
          <button type="button" aria-label={`Agregar uno de ${product.name}`} onClick={() => onQty(qtyMilli + step)} className={stepButton}>
            <Plus size={14} />
          </button>
        </div>
        <div className="min-w-20 text-right">
          <div className="text-sm font-bold tabular-nums text-paper">{money(lineTotal)}</div>
        </div>
        <button
          type="button"
          aria-label={`Quitar ${product.name} del carrito`}
          onClick={onRemove}
          className="grid h-8 w-8 place-items-center rounded-lg text-muted hover:text-danger"
        >
          <Trash2 size={15} />
        </button>
      </div>
    </Card>
  );
}
