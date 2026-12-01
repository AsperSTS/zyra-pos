import { useEffect, useState } from "react";
import { api } from "../../api";
import { money, parseMoney, parseQty, qty } from "../../lib/format";
import { stockReceiveSchema } from "../../schemas";
import type { Product } from "../../bindings";
import { Button, Field, Input, Modal, Select, useToast } from "../../components/ui";

interface StockEntryModalProps {
  open: boolean;
  onClose: () => void;
  product: Product | null;
  onSaved: () => void;
}

export function StockEntryModal({
  open,
  onClose,
  product,
  onSaved,
}: StockEntryModalProps) {
  const notify = useToast();
  const [quantity, setQuantity] = useState("1");
  const [cost, setCost] = useState("");
  const [strategy, setStrategy] = useState<"KEEP" | "NEW_ONLY" | "ALL">("KEEP");
  const [newPrice, setNewPrice] = useState("");
  const [supplier, setSupplier] = useState("");
  const [reference, setReference] = useState("");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [confirmPriceChange, setConfirmPriceChange] = useState(false);

  useEffect(() => {
    if (!open || !product) return;
    setQuantity("1");
    setCost(product.cost_cents != null ? (product.cost_cents / 100).toFixed(2) : "");
    setStrategy("KEEP");
    setNewPrice((product.price_cents / 100).toFixed(2));
    setSupplier("");
    setReference("");
    setNote("");
    setError("");
    setConfirmPriceChange(false);
  }, [open, product]);

  if (!product) return null;

  const parsedQtyMilli = parseQty(quantity);
  const stockAfter = product.stock_milli + parsedQtyMilli;
  const parsedCostCents = cost.trim() ? parseMoney(cost) : null;
  const parsedNewPriceCents = newPrice.trim() ? parseMoney(newPrice) : product.price_cents;

  const handleReceive = async () => {
    const validation = stockReceiveSchema.safeParse({
      productId: product.id,
      qtyMilli: parsedQtyMilli,
      unitCostCents: parsedCostCents,
      priceStrategy: strategy,
      newPriceCents: strategy === "KEEP" ? null : parsedNewPriceCents,
    });
    if (!validation.success) {
      setError(validation.error);
      return;
    }
    // R17: Exigir confirmación antes → después cuando la entrada cambia el precio
    if (strategy !== "KEEP" && parsedNewPriceCents !== product.price_cents && !confirmPriceChange) {
      setConfirmPriceChange(true);
      return;
    }

    setSaving(true);
    setError("");
    try {
      await api.receiveStock({
        productId: product.id,
        qtyMilli: parsedQtyMilli,
        unitCostCents: parsedCostCents,
        priceStrategy: strategy,
        newPriceCents: strategy === "KEEP" ? null : parsedNewPriceCents,
        supplier: supplier.trim() || null,
        reference: reference.trim() || null,
        note: note.trim() || null,
        reason: "compra",
      });
      notify("Mercancía recibida correctamente");
      onSaved();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={confirmPriceChange ? "Confirmar cambio de precio" : "Entrada de mercancía"}
      subtitle={product.name}
      footer={
        <div className="grid grid-cols-2 gap-3">
          <Button
            variant="secondary"
            className="h-11"
            onClick={confirmPriceChange ? () => setConfirmPriceChange(false) : onClose}
            disabled={saving}
          >
            Cancelar
          </Button>
          <Button className="h-11" onClick={handleReceive} disabled={saving}>
            {saving ? "Registrando…" : confirmPriceChange ? "Confirmar entrada y precio" : "Recibir mercancía"}
          </Button>
        </div>
      }
    >
      {confirmPriceChange ? (
        <div className="space-y-2 rounded-xl border border-line bg-ink/40 p-5 text-center">
          <div className="text-xs font-semibold uppercase tracking-wider text-muted">
            Precio de venta antes → después
          </div>
          <div className="text-2xl font-bold tabular-nums">
            <span className="text-muted line-through">{money(product.price_cents)}</span> →{" "}
            <span className="text-good">{money(parsedNewPriceCents)}</span>
          </div>
          <div className="text-xs text-muted">
            Existencia: {qty(product.stock_milli)} →{" "}
            <span className="font-bold text-paper">{qty(stockAfter)}</span> (
            {strategy === "ALL" ? "aplica a todo el inventario" : "aplica al agotar existencia actual"})
          </div>
        </div>
      ) : (
      <div className="space-y-4">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-4 py-2.5 text-xs text-danger">
            {error}
          </div>
        )}

        {/* Resumen Antes -> Después */}
        <div className="grid grid-cols-2 divide-x divide-line rounded-xl border border-line bg-ink/40 py-3 text-center">
          <div className="px-3">
            <div className="text-xs font-semibold uppercase tracking-wider text-muted">Existencia</div>
            <div className="mt-1 text-base font-bold tabular-nums text-paper">
              {qty(product.stock_milli)} → <span className="text-good">{qty(stockAfter)}</span>
            </div>
          </div>
          <div className="px-3">
            <div className="text-xs font-semibold uppercase tracking-wider text-muted">Precio de venta</div>
            <div className="mt-1 text-base font-bold tabular-nums text-paper">
              {strategy === "KEEP" ? (
                money(product.price_cents)
              ) : (
                <span>
                  {money(product.price_cents)} →{" "}
                  <span className="text-good">{money(parsedNewPriceCents)}</span>
                </span>
              )}
            </div>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Field label={`Cantidad (${product.unit})`}>
            <Input
              value={quantity}
              onChange={(e) => setQuantity(e.target.value)}
              inputMode="decimal"
              placeholder="1"
              autoFocus
              className="tabular-nums"
            />
          </Field>
          <Field label="Costo unitario ($)">
            <Input
              value={cost}
              onChange={(e) => setCost(e.target.value)}
              inputMode="decimal"
              placeholder="0.00"
              className="tabular-nums"
            />
          </Field>
        </div>

        <Field label="Estrategia de precio">
          <Select
            value={strategy}
            onChange={(e) => setStrategy(e.target.value as "KEEP" | "NEW_ONLY" | "ALL")}
          >
            <option value="KEEP">Mantener precio actual ({money(product.price_cents)})</option>
            <option value="NEW_ONLY">Precio nuevo solo para esta entrada</option>
            <option value="ALL">Actualizar precio a toda la existencia</option>
          </Select>
        </Field>

        {strategy !== "KEEP" && (
          <Field label="Nuevo precio de venta ($)">
            <Input
              value={newPrice}
              onChange={(e) => setNewPrice(e.target.value)}
              inputMode="decimal"
              placeholder="0.00"
              className="tabular-nums"
            />
          </Field>
        )}

        <div className="grid grid-cols-2 gap-3">
          <Field label="Proveedor">
            <Input
              value={supplier}
              onChange={(e) => setSupplier(e.target.value)}
              placeholder="Opcional"
            />
          </Field>
          <Field label="Factura o remisión">
            <Input
              value={reference}
              onChange={(e) => setReference(e.target.value)}
              placeholder="Folio"
            />
          </Field>
        </div>

        <Field label="Nota">
          <Input
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Opcional"
          />
        </Field>
      </div>
      )}
    </Modal>
  );
}
