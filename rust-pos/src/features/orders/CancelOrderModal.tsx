import { useState } from "react";
import { AlertTriangle } from "lucide-react";
import { api, type OrderDetail } from "../../api";
import { Button, Input, Modal, useToast } from "../../components/ui";
import { money } from "../../lib/format";

export function CancelOrderModal({
  order,
  onClose,
  onCancelled,
}: {
  order: OrderDetail | null;
  onClose: () => void;
  onCancelled: () => void;
}) {
  const toast = useToast();
  const [reason, setReason] = useState("");
  const [refundCash, setRefundCash] = useState(true); // D11: Por omisión devolver efectivo
  const [loading, setLoading] = useState(false);

  if (!order) return null;

  const dep = order.deposit_cents;

  const handleSubmit = async () => {
    if (!reason.trim()) {
      toast("Indique el motivo de la cancelación", "error");
      return;
    }

    setLoading(true);
    try {
      await api.cancelOrder({
        orderId: order.id,
        refundCash,
        reason: reason.trim(),
      });
      toast("Pedido cancelado correctamente", "success");
      onCancelled();
      onClose();
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setLoading(false);
    }
  };

  return (
    <Modal
      open={Boolean(order)}
      onClose={onClose}
      title="Cancelar Pedido"
      subtitle={`Pedido de ${order.customer_name} · Total: ${money(order.total_cents)}`}
      footer={
        <div className="flex items-center justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={loading}>
            Volver
          </Button>
          <Button variant="danger" onClick={() => void handleSubmit()} disabled={loading}>
            {loading ? "Cancelando…" : "Confirmar Cancelación"}
          </Button>
        </div>
      }
    >
      <div className="flex flex-col gap-4">
        {order.kind === "layaway" && (
          <div className="flex items-start gap-2 rounded-xl border border-amber/30 bg-amber/5 p-3 text-xs text-amber">
            <AlertTriangle size={16} className="shrink-0 mt-0.5" />
            <span>
              Al cancelar, los artículos apartados volverán inmediatamente a estar disponibles en el
              inventario de la tienda (R68).
            </span>
          </div>
        )}

        {/* Destino del Anticipo (D11) */}
        {dep > 0 && (
          <div className="space-y-2">
            <label className="block text-xs font-semibold text-paper">
              Destino del anticipo de {money(dep)}:
            </label>
            <div className="grid grid-cols-1 gap-2">
              <label
                className={`flex items-start gap-3 rounded-xl border p-3 cursor-pointer transition-colors ${
                  refundCash
                    ? "border-lime bg-lime/5 text-paper"
                    : "border-line bg-card text-muted hover:border-line-soft"
                }`}
              >
                <input
                  type="radio"
                  name="refund_opt"
                  checked={refundCash}
                  onChange={() => setRefundCash(true)}
                  className="mt-0.5 text-lime"
                />
                <div className="text-xs">
                  <div className="font-semibold text-paper">
                    Devolver anticipo en efectivo ({money(dep)})
                  </div>
                  <div className="text-muted">
                    Opción por omisión (D11). Se descuenta el efectivo de la caja actual.
                  </div>
                </div>
              </label>

              <label
                className={`flex items-start gap-3 rounded-xl border p-3 cursor-pointer transition-colors ${
                  !refundCash
                    ? "border-lime bg-lime/5 text-paper"
                    : "border-line bg-card text-muted hover:border-line-soft"
                }`}
              >
                <input
                  type="radio"
                  name="refund_opt"
                  checked={!refundCash}
                  onChange={() => setRefundCash(false)}
                  className="mt-0.5 text-lime"
                />
                <div className="text-xs">
                  <div className="font-semibold text-paper">
                    Acreditar como Saldo a Favor del Cliente
                  </div>
                  <div className="text-muted">
                    No se entrega dinero físico; el cliente puede usarlo en futuras compras.
                  </div>
                </div>
              </label>
            </div>
          </div>
        )}

        {/* Motivo */}
        <div>
          <label className="mb-1 block text-xs font-medium text-muted">
            Motivo de cancelación <span className="text-danger">*</span>
          </label>
          <Input
            placeholder="Cliente desistió, cambio de planes, etc."
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            autoFocus
          />
        </div>
      </div>
    </Modal>
  );
}
