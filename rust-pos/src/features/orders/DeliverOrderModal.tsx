import { useState } from "react";
import { api, type OrderDetail, type OrderItem } from "../../api";
import { Button, Input, Modal, Select, useToast } from "../../components/ui";
import { money, parseMoney } from "../../lib/format";

export function DeliverOrderModal({
  order,
  onClose,
  onDelivered,
}: {
  order: OrderDetail | null;
  onClose: () => void;
  onDelivered: () => void;
}) {
  const toast = useToast();
  const [method, setMethod] = useState("efectivo");
  const [cashReceivedText, setCashReceivedText] = useState("");
  const [note, setNote] = useState("");
  const [loading, setLoading] = useState(false);

  if (!order) return null;

  const remCents = order.balance_cents;
  const cashReceived = parseMoney(cashReceivedText);
  const changeCents = method === "efectivo" && cashReceived > remCents ? cashReceived - remCents : 0;

  const handleSubmit = async () => {
    if (remCents > 0 && method === "efectivo" && cashReceived > 0 && cashReceived < remCents) {
      toast("El efectivo recibido no alcanza para liquidar el saldo", "error");
      return;
    }

    setLoading(true);
    try {
      await api.deliverOrder({
        orderId: order.id,
        paymentMethod: method,
        payments:
          remCents > 0
            ? [
                {
                  method,
                  amountCents: remCents,
                  reference: null,
                },
              ]
            : null,
        paidCents: method === "efectivo" && cashReceived > 0 ? cashReceived : remCents,
        note: note.trim() || null,
      });
      toast("Pedido entregado y venta registrada con éxito", "success");
      onDelivered();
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
      title="Entregar Mercancía y Liquidar"
      subtitle={`Cliente: ${order.customer_name} · Total: ${money(order.total_cents)}`}
      footer={
        <div className="flex items-center justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={loading}>
            Cancelar
          </Button>
          <Button onClick={() => void handleSubmit()} disabled={loading}>
            {loading ? "Entregando…" : "Confirmar Entrega y Cobro"}
          </Button>
        </div>
      }
    >
      <div className="flex flex-col gap-4">
        {/* Desglose de Pago */}
        <div className="rounded-xl border border-line bg-card p-3 space-y-2 text-xs">
          <div className="flex justify-between text-muted">
            <span>Total de la compra:</span>
            <span className="font-semibold text-paper">{money(order.total_cents)}</span>
          </div>
          {order.deposit_cents > 0 && (
            <div className="flex justify-between text-lime">
              <span>Anticipos previos pagados:</span>
              <span className="font-semibold">- {money(order.deposit_cents)}</span>
            </div>
          )}
          <div className="flex justify-between border-t border-line pt-2 text-sm font-bold">
            <span className="text-paper">Saldo a liquidar hoy:</span>
            <span className="text-lime">{money(remCents)}</span>
          </div>
        </div>

        {/* Artículos que se entregan */}
        <div className="rounded-xl border border-line p-3 text-xs bg-card/30">
          <div className="text-muted font-medium mb-1.5">Artículos a entregar:</div>
          <ul className="space-y-1">
            {order.items.map((it: OrderItem, idx: number) => (
              <li key={idx} className="flex justify-between text-paper">
                <span>
                  {it.qty_milli / 1000} × {it.name}
                </span>
                <span className="text-muted">{money(it.subtotal_cents)}</span>
              </li>
            ))}
          </ul>
        </div>

        {/* Forma de pago si hay saldo */}
        {remCents > 0 ? (
          <div className="space-y-3">
            <div>
              <label className="mb-1 block text-xs font-medium text-muted">
                Forma de pago del saldo restante
              </label>
              <Select value={method} onChange={(e) => setMethod(e.target.value)}>
                <option value="efectivo">Efectivo</option>
                <option value="tarjeta">Tarjeta de débito/crédito</option>
                <option value="transferencia">Transferencia electrónica</option>
              </Select>
            </div>

            {method === "efectivo" && (
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block text-xs font-medium text-muted">
                    Efectivo recibido
                  </label>
                  <Input
                    placeholder={money(remCents)}
                    value={cashReceivedText}
                    onChange={(e) => setCashReceivedText(e.target.value)}
                    autoFocus
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-muted">Cambio</label>
                  <div className="flex h-11 items-center px-3 rounded-xl border border-line bg-card font-bold text-lime text-sm">
                    {money(changeCents)}
                  </div>
                </div>
              </div>
            )}
          </div>
        ) : (
          <div className="rounded-xl border border-lime/30 bg-lime/5 p-3 text-xs text-lime">
            Este pedido ya está totalmente pagado. Al confirmar entrega se generará el ticket de venta.
          </div>
        )}

        {/* Nota */}
        <div>
          <label className="mb-1 block text-xs font-medium text-muted">Nota de entrega</label>
          <Input
            placeholder="Comentarios adicionales al entregar..."
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
        </div>
      </div>
    </Modal>
  );
}
