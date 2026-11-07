import { useState } from "react";
import { api, type OrderDetail } from "../../api";
import { Button, Input, Modal, Select, useToast } from "../../components/ui";
import { money, parseMoney } from "../../lib/format";

export function AddDepositModal({
  order,
  onClose,
  onSaved,
}: {
  order: OrderDetail | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [amountText, setAmountText] = useState("");
  const [method, setMethod] = useState("efectivo");
  const [note, setNote] = useState("");
  const [loading, setLoading] = useState(false);

  if (!order) return null;

  const amountCents = parseMoney(amountText);

  const handleSubmit = async () => {
    if (amountCents <= 0) {
      toast("Indique un monto mayor a cero", "error");
      return;
    }
    if (amountCents > order.balance_cents) {
      toast(
        `El anticipo no puede superar el saldo pendiente (${money(order.balance_cents)})`,
        "error"
      );
      return;
    }

    setLoading(true);
    try {
      await api.addOrderDeposit({
        orderId: order.id,
        amountCents,
        method,
        note: note.trim() || null,
      });
      toast("Abono registrado con éxito", "success");
      onSaved();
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
      title="Agregar Abono o Anticipo"
      subtitle={`Pedido de ${order.customer_name} · Saldo actual: ${money(order.balance_cents)}`}
      footer={
        <div className="flex items-center justify-end gap-2">
          <Button variant="ghost" onClick={onClose} disabled={loading}>
            Cancelar
          </Button>
          <Button onClick={() => void handleSubmit()} disabled={loading || amountCents <= 0}>
            {loading ? "Guardando…" : "Registrar Abono"}
          </Button>
        </div>
      }
    >
      <div className="flex flex-col gap-4">
        {/* Resumen */}
        <div className="grid grid-cols-3 gap-2 rounded-xl bg-card p-3 border border-line text-xs">
          <div>
            <div className="text-muted">Total pedido</div>
            <div className="font-semibold text-paper">{money(order.total_cents)}</div>
          </div>
          <div>
            <div className="text-muted">Abonado</div>
            <div className="font-semibold text-muted">{money(order.deposit_cents)}</div>
          </div>
          <div>
            <div className="text-muted">Saldo restante</div>
            <div className="font-semibold text-lime">{money(order.balance_cents)}</div>
          </div>
        </div>

        {/* Monto y Método */}
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-muted">Monto del abono</label>
            <Input
              placeholder="$0.00"
              value={amountText}
              onChange={(e) => setAmountText(e.target.value)}
              autoFocus
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-muted">Forma de pago</label>
            <Select value={method} onChange={(e) => setMethod(e.target.value)}>
              <option value="efectivo">Efectivo</option>
              <option value="tarjeta">Tarjeta</option>
              <option value="transferencia">Transferencia</option>
            </Select>
          </div>
        </div>

        {/* Nota */}
        <div>
          <label className="mb-1 block text-xs font-medium text-muted">Nota / Referencia</label>
          <Input
            placeholder="Opcional (folio de transferencia, etc.)..."
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
        </div>
      </div>
    </Modal>
  );
}
