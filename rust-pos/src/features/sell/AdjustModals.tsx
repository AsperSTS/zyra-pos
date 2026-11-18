import { useState } from "react";
import { Button, Field, Input, Modal, cn } from "../../components/ui";
import { money, parseMoney } from "../../lib/format";
import type { CartItem, Discount, ItemAdjust } from "./useCarts";

type Mode = "none" | "percent" | "amount";

const QUICK_PERCENTS = [5, 10, 15, 20];

/** Texto de un descuento ya aplicado: «10 %» o «$5.00». */
export function discountText(discount: Discount): string {
  if (discount.percent) return `${discount.percent} %`;
  return money(discount.amountCents ?? 0);
}

const modeOf = (d: Discount | null | undefined): Mode => (d?.percent ? "percent" : d?.amountCents ? "amount" : "none");

/** Lee el campo de descuento: `undefined` si no es válido para el tope dado (centavos). */
function readDiscount(mode: Mode, text: string, maxCents: number): Discount | null | undefined {
  if (mode === "none") return null;
  if (mode === "percent") {
    const percent = Number(text.replace(",", "."));
    return Number.isFinite(percent) && percent > 0 && percent < 100 ? { percent: Math.round(percent * 100) / 100 } : undefined;
  }
  const cents = parseMoney(text);
  return cents > 0 && cents < maxCents ? { amountCents: cents } : undefined;
}

/** Vista previa del descuento sobre un importe: el núcleo vuelve a calcularlo al cotizar. */
const preview = (discount: Discount | null | undefined, grossCents: number) =>
  discount?.percent ? Math.round((grossCents * discount.percent) / 100) : (discount?.amountCents ?? 0);

function DiscountFields({
  mode,
  setMode,
  text,
  setText,
  error,
}: {
  mode: Mode;
  setMode: (mode: Mode) => void;
  text: string;
  setText: (text: string) => void;
  error: string;
}) {
  const options: { id: Mode; label: string }[] = [
    { id: "none", label: "Sin descuento" },
    { id: "percent", label: "Porcentaje" },
    { id: "amount", label: "Monto" },
  ];
  return (
    <div className="space-y-3">
      <div role="radiogroup" aria-label="Tipo de descuento" className="grid grid-cols-3 gap-1.5">
        {options.map((o) => (
          <button
            key={o.id}
            type="button"
            role="radio"
            aria-checked={mode === o.id}
            onClick={() => {
              setMode(o.id);
              setText("");
            }}
            className={cn(
              "min-h-11 rounded-lg border px-2 text-[13px] font-semibold transition-colors",
              mode === o.id ? "border-lime bg-lime text-ink" : "border-control-line bg-surface text-muted hover:text-paper",
            )}
          >
            {o.label}
          </button>
        ))}
      </div>
      {mode !== "none" && (
        <div>
          <Field label={mode === "percent" ? "Porcentaje de descuento (%)" : "Monto de descuento ($)"}>
            <Input value={text} onChange={(e) => setText(e.target.value)} inputMode="decimal" autoFocus className="h-12 text-xl font-bold" placeholder={mode === "percent" ? "10" : "5.00"} />
          </Field>
          {error && <p className="mt-1 text-xs text-danger">{error}</p>}
        </div>
      )}
      {mode === "percent" && (
        <div className="flex flex-wrap gap-1.5" aria-label="Porcentajes frecuentes">
          {QUICK_PERCENTS.map((p) => (
            <button
              key={p}
              type="button"
              onClick={() => setText(String(p))}
              className="min-h-10 rounded-lg border border-control-line bg-surface px-3 text-[13px] font-semibold text-muted hover:text-paper"
            >
              {p} %
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/**
 * Descuento y precio de un renglón. El precio manual pide permiso, motivo y muestra el
 * «antes → después» (R25, R60); el descuento no puede dejar el renglón en cero (R21).
 */
export function ItemAdjustModal({
  item,
  canChangePrice,
  onApply,
  onClose,
}: {
  item: CartItem;
  canChangePrice: boolean;
  onApply: (change: ItemAdjust) => void;
  onClose: () => void;
}) {
  const listPrice = item.product.price_cents;
  const [mode, setMode] = useState<Mode>(modeOf(item.discount));
  const [text, setText] = useState(item.discount?.percent ? String(item.discount.percent) : item.discount?.amountCents ? (item.discount.amountCents / 100).toFixed(2) : "");
  const [priceText, setPriceText] = useState(item.priceCents === undefined ? "" : (item.priceCents / 100).toFixed(2));
  const [reason, setReason] = useState(item.priceReason ?? "");
  const [error, setError] = useState("");

  const newPrice = priceText.trim() === "" ? null : parseMoney(priceText);
  const priceChanged = newPrice !== null && newPrice !== listPrice;
  const unit = priceChanged && newPrice > 0 ? newPrice : listPrice;
  const gross = Math.round((item.qtyMilli * unit) / 1000);
  const discount = readDiscount(mode, text, gross);
  const after = gross - preview(discount, gross);

  const apply = () => {
    if (discount === undefined) return setError(mode === "percent" ? "Escriba un porcentaje mayor que 0 y menor que 100." : "Escriba un monto mayor que cero y menor al importe del renglón.");
    if (newPrice !== null && newPrice <= 0) return setError("Escriba un precio mayor que cero.");
    if (priceChanged && reason.trim().length < 3) return setError("Indique el motivo del cambio de precio.");
    onApply({
      discount,
      price: priceChanged ? { cents: newPrice, reason: reason.trim() } : null,
    });
    onClose();
  };
  const hasAdjust = Boolean(item.discount) || item.priceCents !== undefined;

  return (
    <Modal
      open
      onClose={onClose}
      title="Ajustar renglón"
      subtitle={item.product.name}
      footer={
        <div className="grid grid-cols-2 gap-2">
          {hasAdjust ? (
            <Button variant="secondary" className="h-12" onClick={() => { onApply({ discount: null, price: null }); onClose(); }}>
              Quitar ajustes
            </Button>
          ) : (
            <Button variant="secondary" className="h-12" onClick={onClose}>
              Cancelar
            </Button>
          )}
          <Button className="h-12" onClick={apply}>
            Aplicar
          </Button>
        </div>
      }
    >
      <div className="space-y-5">
        <section aria-label="Descuento" className="space-y-2">
          <h3 className="text-sm font-semibold">Descuento</h3>
          <DiscountFields mode={mode} setMode={(m) => { setMode(m); setError(""); }} text={text} setText={(t) => { setText(t); setError(""); }} error={mode !== "none" && discount === undefined && text ? "Valor no válido." : ""} />
        </section>

        {canChangePrice && (
          <section aria-label="Precio" className="space-y-2 border-t border-line pt-4">
            <h3 className="text-sm font-semibold">Precio unitario</h3>
            <Field label="Precio nuevo ($)" hint={`Precio de lista: ${money(listPrice)}`}>
              <Input value={priceText} onChange={(e) => { setPriceText(e.target.value); setError(""); }} inputMode="decimal" placeholder="Igual al de lista" />
            </Field>
            {priceChanged && (
              <>
                <p className="rounded-lg bg-card px-3 py-2 text-[13px]">
                  Precio anterior <strong>{money(listPrice)}</strong> → Nuevo precio <strong>{money(newPrice ?? 0)}</strong>
                </p>
                <Field label="Motivo del cambio">
                  <Input value={reason} onChange={(e) => { setReason(e.target.value); setError(""); }} placeholder="Ej. producto dañado, precio de mayoreo" />
                </Field>
              </>
            )}
          </section>
        )}

        <div className="flex items-baseline justify-between rounded-xl border border-line bg-card px-4 py-3">
          <span className="text-[13px] text-muted">Importe del renglón</span>
          <span className="text-lg font-semibold tabular-nums">
            {after !== gross && <span className="mr-2 text-[13px] font-normal text-muted line-through">{money(gross)}</span>}
            {money(Math.max(0, after))}
          </span>
        </div>
        {error && (
          <p role="alert" className="text-[13px] text-danger">
            {error}
          </p>
        )}
      </div>
    </Modal>
  );
}

/** Descuento a toda la venta: se reparte entre los renglones al cotizar y cobrar. */
export function CartDiscountModal({
  discount,
  subtotalCents,
  onApply,
  onClose,
}: {
  discount: Discount | null;
  subtotalCents: number;
  onApply: (discount: Discount | null) => void;
  onClose: () => void;
}) {
  const [mode, setMode] = useState<Mode>(modeOf(discount));
  const [text, setText] = useState(discount?.percent ? String(discount.percent) : discount?.amountCents ? (discount.amountCents / 100).toFixed(2) : "");
  const [error, setError] = useState("");
  const parsed = readDiscount(mode, text, subtotalCents);
  const after = subtotalCents - preview(parsed, subtotalCents);

  const apply = () => {
    if (parsed === undefined) return setError(mode === "percent" ? "Escriba un porcentaje mayor que 0 y menor que 100." : "Escriba un monto mayor que cero y menor al subtotal.");
    onApply(parsed);
    onClose();
  };
  return (
    <Modal
      open
      onClose={onClose}
      title="Descuento a la venta"
      subtitle={`Subtotal ${money(subtotalCents)}`}
      footer={
        <div className="grid grid-cols-2 gap-2">
          <Button variant="secondary" className="h-12" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="h-12" onClick={apply}>
            Aplicar
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        <DiscountFields mode={mode} setMode={(m) => { setMode(m); setError(""); }} text={text} setText={(t) => { setText(t); setError(""); }} error={mode !== "none" && parsed === undefined && text ? "Valor no válido." : ""} />
        <div className="flex items-baseline justify-between rounded-xl border border-line bg-card px-4 py-3">
          <span className="text-[13px] text-muted">Total con descuento</span>
          <span className="text-lg font-semibold tabular-nums">{money(Math.max(0, after))}</span>
        </div>
        {error && (
          <p role="alert" className="text-[13px] text-danger">
            {error}
          </p>
        )}
      </div>
    </Modal>
  );
}
