import { useEffect, useState } from "react";
import { AlertCircle } from "lucide-react";
import { api, type SaleForReturn } from "../../api";
import { money, parseQty, paymentLabel, qty } from "../../lib/format";
import { Button, Field, Input, Modal, Select, Spinner, useToast } from "../../components/ui";

interface RefundModalProps {
  open: boolean;
  saleId: string | null;
  onClose: () => void;
  onSaved: () => void;
}

export function RefundModal({ open, saleId, onClose, onSaved }: RefundModalProps) {
  const notify = useToast();
  const [sale, setSale] = useState<SaleForReturn | null>(null);
  const [loading, setLoading] = useState(true);
  const [returnQtys, setReturnQtys] = useState<Record<string, number>>({});
  const [restockMap, setRestockMap] = useState<Record<string, boolean>>({});
  const [reasonCode, setReasonCode] = useState("arrepentimiento");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open || !saleId) return;
    setLoading(true);
    setError("");
    setReturnQtys({});
    setRestockMap({});
    api.getSaleForReturn(saleId)
      .then((data) => {
        setSale(data);
        const initialQtys: Record<string, number> = {};
        const initialRestock: Record<string, boolean> = {};
        for (const item of data.items) {
          initialQtys[item.id] = 0;
          initialRestock[item.id] = true;
        }
        setReturnQtys(initialQtys);
        setRestockMap(initialRestock);
      })
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, [open, saleId]);

  if (!saleId) return null;

  // Cálculo proporcional de reembolso por línea (R34a)
  let totalRefundCents = 0;
  let hasItemsToReturn = false;

  if (sale?.items) {
    for (const item of sale.items) {
      const q = returnQtys[item.id] || 0;
      if (q > 0) {
        hasItemsToReturn = true;
        const lineTotal = item.paid_cents || 0;
        const totalQty = item.qty_milli || 1000;
        const proportional = Math.round((lineTotal * q) / totalQty);
        totalRefundCents += Math.min(item.available_cents, proportional);
      }
    }
  }

  const handleProcessRefund = async () => {
    if (!hasItemsToReturn) {
      setError("Indica al menos una cantidad a devolver.");
      return;
    }

    const items = Object.entries(returnQtys)
      .filter(([_, q]) => q > 0)
      .map(([saleItemId, qtyMilli]) => ({
        saleItemId,
        qtyMilli,
        restock: restockMap[saleItemId] ?? true,
      }));

    setSaving(true);
    setError("");
    try {
      await api.registerRefund({
        saleId,
        items,
        reason: note.trim() || reasonCode,
        reasonCode,
      });
      notify(`Devolución por ${money(totalRefundCents)} registrada`);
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
      title="Devolución de mercancía"
      subtitle={sale ? `Ticket ${sale.folio} · Total original ${money(sale.total_cents)}` : "Cargando…"}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button
            variant="danger"
            className="flex-1"
            onClick={handleProcessRefund}
            disabled={saving || !hasItemsToReturn}
          >
            {saving ? "Procesando…" : `Reembolsar ${money(totalRefundCents)}`}
          </Button>
        </div>
      }
    >
      <div className="space-y-3.5">
        {error && (
          <div className="flex items-center gap-2 rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            <AlertCircle size={15} className="shrink-0" />
            <span>{error}</span>
          </div>
        )}

        {loading ? (
          <div className="py-8 text-center"><Spinner /></div>
        ) : !sale ? null : (
          <>
            <div className="rounded-xl border border-line bg-ink p-3 text-xs">
              <div className="flex justify-between">
                <span className="text-muted">Cliente:</span>
                <span className="font-semibold">{sale.customer_name || "Venta de mostrador"}</span>
              </div>
              <div className="mt-1 flex justify-between">
                <span className="text-muted">Método de pago original:</span>
                <span className="font-semibold">{paymentLabel(sale.payment_method)}</span>
              </div>
            </div>

            <div className="space-y-2">
              <div className="text-xs font-semibold text-muted">Artículos de la venta (cantidades a devolver)</div>
              {sale.items.map((item) => {
                const maxQty = item.available_qty_milli / 1000;
                const currentQty = (returnQtys[item.id] || 0) / 1000;
                const isRestock = restockMap[item.id] ?? true;

                if (item.available_qty_milli <= 0) {
                  return (
                    <div key={item.id} className="rounded-xl border border-line/40 bg-card/40 p-2.5 text-xs text-muted">
                      <span>{item.name} (Devuelto en su totalidad)</span>
                    </div>
                  );
                }

                return (
                  <div key={item.id} className="rounded-xl border border-line bg-card p-3 text-xs">
                    <div className="flex justify-between font-semibold">
                      <span>{item.name}</span>
                      <span>{money(item.unit_price_cents)} c/u</span>
                    </div>
                    <div className="mt-1 flex items-center justify-between text-muted">
                      <span>Disponible para devolver: {qty(item.available_qty_milli)}</span>
                      <div className="flex items-center gap-2">
                        <label htmlFor={`devolver-${item.id}`} className="text-[11px]">Devolver:</label>
                        <Input
                          id={`devolver-${item.id}`}
                          aria-label={`Devolver ${item.name}`}
                          type="number"
                          min="0"
                          max={maxQty}
                          step="any"
                          value={currentQty === 0 ? "" : currentQty}
                          placeholder="0"
                          onChange={(e) => {
                            const milli = Math.max(0, Math.min(item.available_qty_milli, parseQty(e.target.value)));
                            setReturnQtys({ ...returnQtys, [item.id]: milli });
                          }}
                          className="h-8 w-20 text-center text-xs font-bold"
                        />
                      </div>
                    </div>
                    {currentQty > 0 && (
                      <div className="mt-2 flex items-center justify-between border-t border-line/60 pt-2 text-[11px]">
                        <label className="flex items-center gap-1.5 cursor-pointer">
                          <input
                            type="checkbox"
                            checked={isRestock}
                            onChange={(e) => setRestockMap({ ...restockMap, [item.id]: e.target.checked })}
                            className="rounded border-line bg-ink accent-lime"
                          />
                          <span>Reingresar al inventario (buen estado)</span>
                        </label>
                        <span className="font-semibold text-danger">
                          Reembolso: {money(Math.round((item.paid_cents * (currentQty * 1000)) / (item.qty_milli || 1000)))}
                        </span>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            <div className="grid grid-cols-2 gap-2">
              <Field label="Motivo de la devolución">
                <Select value={reasonCode} onChange={(e) => setReasonCode(e.target.value)}>
                  <option value="arrepentimiento">Arrepentimiento del cliente</option>
                  <option value="defecto">Producto defectuoso / roto</option>
                  <option value="cambio">Cambio por otro producto</option>
                  <option value="error_cobro">Error en el cobro</option>
                  <option value="otro">Otro motivo</option>
                </Select>
              </Field>
              <Field label="Nota / Comentarios" hint="Opcional">
                <Input
                  value={note}
                  onChange={(e) => setNote(e.target.value)}
                  placeholder="Detalles de la devolución"
                />
              </Field>
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}
