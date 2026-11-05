import { useEffect, useState } from "react";
import { api } from "../api";
import { parseQty, qty } from "../lib/format";
import type { Product } from "../bindings";
import { Button, Field, Input, Modal, Select, useToast } from "./ui";

export function StockModal({
  open,
  onClose,
  product,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  product: Product | null;
  onSaved: () => void;
}) {
  const notify = useToast();
  const [amount, setAmount] = useState("1");
  const [reason, setReason] = useState("compra");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setAmount("1");
    setReason("compra");
    setNote("");
    setError("");
  }, [open, product]);

  if (!product) return null;

  const delta = parseQty(amount);
  const result = product.stock_milli + delta;

  const save = async () => {
    if (delta === 0) {
      setError("La cantidad debe ser distinta de cero.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.addStock({
        productId: product.id,
        deltaMilli: delta,
        reason,
        note: note.trim(),
      });
      notify("Inventario actualizado");
      onSaved();
      onClose();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Mover inventario"
      subtitle={product.name}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={save} disabled={saving}>
            {saving ? "Guardando…" : "Aplicar"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <div className="grid grid-cols-3 gap-2 rounded-xl border border-line bg-ink p-3 text-center">
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">Ahora</div>
            <div className="text-lg font-semibold">{qty(product.stock_milli)}</div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">Movimiento</div>
            <div className={`text-lg font-semibold ${delta >= 0 ? "text-lime" : "text-danger"}`}>
              {delta >= 0 ? "+" : ""}
              {qty(delta)}
            </div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">Queda</div>
            <div className={`text-lg font-semibold ${result < 0 ? "text-danger" : ""}`}>
              {qty(result)}
            </div>
          </div>
        </div>

        <Field label="Cantidad" hint="Usa negativo para merma o ajuste hacia abajo.">
          <Input
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            inputMode="decimal"
            autoFocus
          />
        </Field>

        <Field label="Motivo">
          <Select value={reason} onChange={(event) => setReason(event.target.value)}>
            <option value="compra">Compra / entrada</option>
            <option value="ajuste">Ajuste</option>
            <option value="conteo">Conteo físico</option>
            <option value="merma">Merma / roto</option>
          </Select>
        </Field>

        <Field label="Nota">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Proveedor, factura, motivo…"
          />
        </Field>

        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}
