import { useEffect, useState } from "react";
import { Minus, Plus, SlidersHorizontal, Trash2 } from "lucide-react";
import type { QuoteLineResult } from "../../api";
import { money, parseQty, qty } from "../../lib/format";
import { Card } from "../../components/ui";
import { discountText } from "./AdjustModals";
import type { CartItem } from "./useCarts";

/** Un renglón del carrito: nombre, precio vigente, promoción, cantidad y total de la línea. */
export function CartLine({
  item,
  quote,
  onQty,
  onRemove,
  onAdjust,
}: {
  item: CartItem;
  quote: QuoteLineResult | undefined;
  onQty: (milli: number) => void;
  onRemove: () => void;
  /** Abre el descuento y el precio del renglón; sin él, el renglón no se ajusta. */
  onAdjust?: () => void;
}) {
  const { product, qtyMilli } = item;
  // Los productos por peso o volumen suben de a medio; los de pieza, de a uno.
  const byPiece = product.unit === "PIEZA" || product.unit === "PZA";
  const step = byPiece ? 1000 : 500;
  // La cantidad se puede escribir: a granel se vende lo que marca la báscula (0.350 kg), no
  // solo de medio en medio. Se toca la cantidad para escribirla.
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(qty(qtyMilli));
  useEffect(() => setText(qty(qtyMilli)), [qtyMilli]);
  const commit = () => {
    setEditing(false);
    const milli = parseQty(text);
    const valid = milli > 0 && (!byPiece || milli % 1000 === 0);
    if (valid && milli !== qtyMilli) onQty(milli);
    else setText(qty(qtyMilli));
  };
  const lineTotal = quote?.netCents ?? quote?.subtotalCents ?? product.price_cents;
  const stepButton =
    "grid h-8 w-8 place-items-center rounded-lg border border-line bg-surface text-paper hover:bg-line-soft";

  return (
    <Card className="p-3" label={product.name}>
      {/* En el teléfono el nombre ocupa su propio renglón: junto a los controles quedaba en "C…". */}
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 md:grid md:grid-cols-[minmax(0,1fr)_11rem_6rem_2rem] md:gap-3">
        <button
          type="button"
          onClick={onAdjust}
          disabled={!onAdjust}
          aria-label={`Ajustar descuento o precio de ${product.name}`}
          className="flex min-h-12 min-w-0 basis-full items-center gap-2 rounded-lg text-left disabled:cursor-default sm:flex-1 sm:basis-0"
        >
          <span className="min-w-0 flex-1">
            <span className="block truncate text-sm font-semibold text-paper">{product.name}</span>
            <span className="flex flex-wrap items-center gap-2 text-xs tabular-nums text-muted">
              <span>
                {money(quote?.unitPriceCents ?? product.price_cents)} /{product.unit}
              </span>
              {item.priceCents !== undefined && <span className="rounded bg-warn/15 px-1.5 py-0.5 font-bold text-warn">Precio manual</span>}
              {quote?.promoName ? (
                <span className="rounded bg-lime/15 px-1.5 py-0.5 text-xs font-bold text-lime">
                  {quote.promoName} (-{money(quote.discountCents)})
                </span>
              ) : (
                item.discount && (
                  <span className="rounded bg-lime/15 px-1.5 py-0.5 text-xs font-bold text-lime">
                    Descuento {discountText(item.discount)} (-{money(quote?.discountCents ?? 0)})
                  </span>
                )
              )}
            </span>
          </span>
          {onAdjust && <SlidersHorizontal size={16} className="shrink-0 text-muted" aria-hidden="true" />}
        </button>
        {/* Teléfono: la cantidad va a la derecha (pulgar) y quitar el renglón, a la izquierda,
            lejos del pulgar para no borrarlo sin querer. En escritorio, el orden de siempre. */}
        <div className="order-3 ml-auto flex items-center gap-2 sm:order-none sm:ml-0 md:justify-center">
          <button type="button" aria-label={`Quitar uno de ${product.name}`} onClick={() => onQty(qtyMilli - step)} className={stepButton}>
            <Minus size={14} />
          </button>
          {editing ? (
            <input
              value={text}
              autoFocus
              onChange={(e) => setText(e.target.value)}
              onFocus={(e) => e.currentTarget.select()}
              onBlur={commit}
              onKeyDown={(e) => {
                // El Enter es del campo: no debe llegar al lector de códigos ni al buscador.
                e.stopPropagation();
                if (e.key === "Enter") e.currentTarget.blur();
                if (e.key === "Escape") {
                  setText(qty(qtyMilli));
                  setEditing(false);
                }
              }}
              inputMode={byPiece ? "numeric" : "decimal"}
              aria-label={`Cantidad de ${product.name} en ${product.unit}`}
              className="h-8 w-20 rounded-lg border border-lime bg-surface text-center text-xs font-bold tabular-nums text-paper focus:outline-none"
            />
          ) : (
            <button
              type="button"
              onClick={() => setEditing(true)}
              aria-label={`Cambiar cantidad de ${product.name}: ${qty(qtyMilli)} ${product.unit}`}
              className="h-8 min-w-20 rounded-lg border border-transparent px-1 text-center text-xs font-bold tabular-nums text-paper hover:border-line hover:bg-surface"
            >
              {qty(qtyMilli)} {product.unit}
            </button>
          )}
          <button type="button" aria-label={`Agregar uno de ${product.name}`} onClick={() => onQty(qtyMilli + step)} className={stepButton}>
            <Plus size={14} />
          </button>
        </div>
        <div className="order-2 min-w-20 sm:order-none sm:text-right">
          <div className="text-sm font-bold tabular-nums text-paper">{money(lineTotal)}</div>
        </div>
        <button
          type="button"
          aria-label={`Quitar ${product.name} del carrito`}
          onClick={onRemove}
          className="order-1 grid h-8 w-8 place-items-center rounded-lg text-muted hover:text-danger sm:order-none"
        >
          <Trash2 size={15} />
        </button>
      </div>
    </Card>
  );
}
