import { useId, useState } from "react";
import { Button, Input, Modal, cn } from "../../components/ui";
import { money, parseMoney } from "../../lib/format";
import type { CartItem, Discount, ItemAdjust } from "./useCarts";

type Mode = "none" | "percent" | "amount";

const QUICK_PERCENTS = [5, 10, 15, 20];

/** Texto de un descuento ya aplicado: «10 %» o «$5.00». */
export function discountText(discount: Discount): string {
  if (discount.percent) return `${discount.percent} %`;
  return money(discount.amountCents ?? 0);
}

const modeOf = (d: Discount | null | undefined): Mode =>
  d?.percent ? "percent" : d?.amountCents ? "amount" : "none";

/** Lee el campo de descuento: `undefined` si no es válido para el tope dado (centavos). */
function readDiscount(mode: Mode, text: string, maxCents: number): Discount | null | undefined {
  if (mode === "none") return null;
  if (mode === "percent") {
    const percent = Number(text.replace(",", "."));
    return Number.isFinite(percent) && percent > 0 && percent < 100
      ? { percent: Math.round(percent * 100) / 100 }
      : undefined;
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
  const inputId = useId();
  const options: { id: Mode; label: string }[] = [
    { id: "none", label: "Sin descuento" },
    { id: "percent", label: "Porcentaje" },
    { id: "amount", label: "Monto" },
  ];
  const numericPercent = Number(text.replace(",", "."));

  return (
    <div className="space-y-4">
      <div
        role="radiogroup"
        aria-label="Tipo de descuento"
        className="grid grid-cols-3 gap-1 rounded-xl border border-line bg-ink/50 p-1"
      >
        {options.map((o) => {
          const active = mode === o.id;
          return (
            <button
              key={o.id}
              type="button"
              role="radio"
              aria-checked={active}
              onClick={() => {
                setMode(o.id);
                setText("");
              }}
              className={cn(
                "h-10 rounded-lg px-2 text-[13px] font-semibold transition-colors",
                active
                  ? "bg-paper text-surface"
                  : "text-muted hover:text-paper",
              )}
            >
              {o.label}
            </button>
          );
        })}
      </div>

      {mode !== "none" && (
        <div className="space-y-3">
          <div>
            <label
              htmlFor={inputId}
              className="mb-1.5 block text-xs font-semibold uppercase tracking-wider text-muted"
            >
              {mode === "percent" ? "Porcentaje de descuento" : "Monto de descuento"}
            </label>
            <div className="relative">
              {mode === "amount" && (
                <span
                  aria-hidden="true"
                  className="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-lg font-semibold text-muted"
                >
                  $
                </span>
              )}
              <Input
                id={inputId}
                value={text}
                onChange={(e) => setText(e.target.value)}
                onFocus={(e) => e.currentTarget.select()}
                inputMode="decimal"
                autoFocus
                placeholder={mode === "percent" ? "0" : "0.00"}
                className={cn(
                  "h-12 text-xl font-bold tabular-nums placeholder:font-normal placeholder:text-muted",
                  mode === "amount" ? "pl-9 pr-4" : "pl-4 pr-10",
                )}
              />
              {mode === "percent" && (
                <span
                  aria-hidden="true"
                  className="pointer-events-none absolute right-4 top-1/2 -translate-y-1/2 text-lg font-semibold text-muted"
                >
                  %
                </span>
              )}
            </div>
            {error && <p className="mt-1.5 text-xs text-danger">{error}</p>}
          </div>

          {mode === "percent" && (
            <div className="grid grid-cols-4 gap-2" aria-label="Porcentajes frecuentes">
              {QUICK_PERCENTS.map((p) => {
                const selected = text.trim() !== "" && numericPercent === p;
                return (
                  <button
                    key={p}
                    type="button"
                    aria-pressed={selected}
                    onClick={() => setText(String(p))}
                    className={cn(
                      "inline-flex h-10 items-center justify-center rounded-lg border px-2 text-xs font-semibold tabular-nums transition-all duration-150 active:scale-[0.98]",
                      selected
                        ? "border-paper bg-paper text-surface hover:bg-paper/90"
                        : "border-control-line bg-surface text-paper hover:bg-line-soft",
                    )}
                  >
                    {p} %
                  </button>
                );
              })}
            </div>
          )}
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
  const priceInputId = useId();
  const reasonInputId = useId();
  const listPrice = item.product.price_cents;
  const [mode, setMode] = useState<Mode>(modeOf(item.discount));
  const [text, setText] = useState(
    item.discount?.percent
      ? String(item.discount.percent)
      : item.discount?.amountCents
        ? (item.discount.amountCents / 100).toFixed(2)
        : "",
  );
  const [priceText, setPriceText] = useState(
    item.priceCents === undefined ? "" : (item.priceCents / 100).toFixed(2),
  );
  const [reason, setReason] = useState(item.priceReason ?? "");
  const [error, setError] = useState("");

  const newPrice = priceText.trim() === "" ? null : parseMoney(priceText);
  const priceChanged = newPrice !== null && newPrice !== listPrice;
  const unit = priceChanged && newPrice > 0 ? newPrice : listPrice;
  const gross = Math.round((item.qtyMilli * unit) / 1000);
  const discount = readDiscount(mode, text, gross);
  const savedCents = preview(discount, gross);
  const after = Math.max(0, gross - savedCents);

  const apply = () => {
    if (discount === undefined) {
      return setError(
        mode === "percent"
          ? "Escriba un porcentaje mayor que 0 y menor que 100."
          : "Escriba un monto mayor que cero y menor al importe.",
      );
    }
    if (newPrice !== null && newPrice <= 0) return setError("Escriba un precio mayor que cero.");
    if (priceChanged && reason.trim().length < 3) return setError("Indique el motivo del cambio.");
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
        <div className="grid grid-cols-2 gap-3">
          {hasAdjust ? (
            <Button
              variant="secondary"
              className="h-11"
              onClick={() => {
                onApply({ discount: null, price: null });
                onClose();
              }}
            >
              Quitar ajustes
            </Button>
          ) : (
            <Button variant="secondary" className="h-11" onClick={onClose}>
              Cancelar
            </Button>
          )}
          <Button className="h-11" onClick={apply}>
            Aplicar
          </Button>
        </div>
      }
    >
      <div className="space-y-5">
        <section aria-label="Descuento" className="space-y-2">
          <div className="text-xs font-semibold uppercase tracking-wider text-muted">Descuento</div>
          <DiscountFields
            mode={mode}
            setMode={(m) => {
              setMode(m);
              setError("");
            }}
            text={text}
            setText={(t) => {
              setText(t);
              setError("");
            }}
            error={mode !== "none" && discount === undefined && text ? "Valor no válido." : ""}
          />
        </section>

        {canChangePrice && (
          <section aria-label="Precio" className="space-y-3 border-t border-line pt-4">
            <div>
              <div className="mb-1.5 flex items-baseline justify-between gap-2">
                <label
                  htmlFor={priceInputId}
                  className="text-xs font-semibold uppercase tracking-wider text-muted"
                >
                  Precio nuevo
                </label>
                <span className="text-xs tabular-nums text-muted">
                  Lista: {money(listPrice)}
                </span>
              </div>
              <div className="relative">
                <span
                  aria-hidden="true"
                  className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-sm font-semibold text-muted"
                >
                  $
                </span>
                <Input
                  id={priceInputId}
                  value={priceText}
                  onChange={(e) => {
                    setPriceText(e.target.value);
                    setError("");
                  }}
                  inputMode="decimal"
                  placeholder={(listPrice / 100).toFixed(2)}
                  className="pl-8 tabular-nums placeholder:text-muted"
                />
              </div>
            </div>

            {priceChanged && (newPrice ?? 0) > 0 && (
              <div className="space-y-3">
                <p className="rounded-xl border border-line bg-ink/40 px-3.5 py-2.5 text-[13px] text-paper tabular-nums">
                  Precio anterior: <strong>{money(listPrice)}</strong> →{" "}
                  <strong>{money(newPrice ?? 0)}</strong>
                </p>
                <div>
                  <label
                    htmlFor={reasonInputId}
                    className="mb-1.5 block text-xs font-semibold uppercase tracking-wider text-muted"
                  >
                    Motivo del cambio
                  </label>
                  <Input
                    id={reasonInputId}
                    value={reason}
                    onChange={(e) => {
                      setReason(e.target.value);
                      setError("");
                    }}
                    placeholder="Ej. mayoreo, empaque dañado"
                  />
                </div>
              </div>
            )}
          </section>
        )}

        <div className="flex items-center justify-between gap-3 rounded-xl border border-line bg-ink/40 px-4 py-3">
          <span className="text-sm font-medium text-muted">Importe</span>
          <div className="flex items-baseline gap-2 tabular-nums">
            {savedCents > 0 && (
              <span className="text-xs text-muted line-through">{money(gross)}</span>
            )}
            <span className="text-lg font-bold text-paper">{money(after)}</span>
          </div>
        </div>

        {error && (
          <p
            role="alert"
            className="rounded-xl border border-danger/30 bg-danger/10 px-4 py-2.5 text-xs text-danger"
          >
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
  const [text, setText] = useState(
    discount?.percent
      ? String(discount.percent)
      : discount?.amountCents
        ? (discount.amountCents / 100).toFixed(2)
        : "",
  );
  const [error, setError] = useState("");
  const parsed = readDiscount(mode, text, subtotalCents);
  const savedCents = preview(parsed, subtotalCents);
  const after = Math.max(0, subtotalCents - savedCents);

  const apply = () => {
    if (parsed === undefined) {
      return setError(
        mode === "percent"
          ? "Escriba un porcentaje mayor que 0 y menor que 100."
          : "Escriba un monto mayor que cero y menor al subtotal.",
      );
    }
    onApply(parsed);
    onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title="Descuento a la venta"
      subtitle={`Subtotal: ${money(subtotalCents)}`}
      footer={
        <div className="grid grid-cols-2 gap-3">
          <Button variant="secondary" className="h-11" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="h-11" onClick={apply}>
            Aplicar
          </Button>
        </div>
      }
    >
      <div className="space-y-5">
        <DiscountFields
          mode={mode}
          setMode={(m) => {
            setMode(m);
            setError("");
          }}
          text={text}
          setText={(t) => {
            setText(t);
            setError("");
          }}
          error={mode !== "none" && parsed === undefined && text ? "Valor no válido." : ""}
        />

        <div className="flex items-center justify-between gap-3 rounded-xl border border-line bg-ink/40 px-4 py-3">
          <div>
            <div className="text-sm font-medium text-muted">Total</div>
            {savedCents > 0 && (
              <div className="text-xs font-semibold tabular-nums text-good">
                Descuento: −{money(savedCents)}
              </div>
            )}
          </div>
          <div className="flex items-baseline gap-2 tabular-nums">
            {savedCents > 0 && (
              <span className="text-xs text-muted line-through">{money(subtotalCents)}</span>
            )}
            <span className="text-lg font-bold text-paper">{money(after)}</span>
          </div>
        </div>

        {error && (
          <p
            role="alert"
            className="rounded-xl border border-danger/30 bg-danger/10 px-4 py-2.5 text-xs text-danger"
          >
            {error}
          </p>
        )}
      </div>
    </Modal>
  );
}
