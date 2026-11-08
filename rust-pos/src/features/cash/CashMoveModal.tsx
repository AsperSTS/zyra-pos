import { useState } from "react";
import { api } from "../../api";
import { parseMoney } from "../../lib/format";
import { cashMoveSchema } from "../../schemas";
import { Button, Field, Input, Modal, Select } from "../../components/ui";

interface CashMoveModalProps {
  kind: "in" | "out" | null;
  onClose: () => void;
  onSaved: () => void;
}

export function CashMoveModal({ kind, onClose, onSaved }: CashMoveModalProps) {
  const [amount, setAmount] = useState("");
  const [reason, setReason] = useState(kind === "in" ? "cambio" : "retiro");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  if (!kind) return null;

  const isEntry = kind === "in";

  const handleSubmit = async () => {
    const cents = parseMoney(amount);
    const validation = cashMoveSchema.safeParse({
      kind,
      amountCents: cents,
      reason: reason.trim(),
    });
    if (!validation.success) {
      setError(validation.error);
      return;
    }

    setSaving(true);
    setError("");
    try {
      await api.addCashMove({
        kind,
        amountCents: cents,
        reason: `${reason}: ${note}`.trim(),
      });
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
      open={Boolean(kind)}
      onClose={onClose}
      title={isEntry ? "Entrada de efectivo" : "Retiro de efectivo"}
      subtitle={isEntry ? "Ingreso manual a la caja" : "Salida manual de la caja"}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={handleSubmit} disabled={saving}>
            {saving ? "Registrando…" : isEntry ? "Registrar entrada" : "Registrar retiro"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        <Field label="Monto ($)">
          <Input
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            inputMode="decimal"
            placeholder="0.00"
            className="h-12 text-xl font-bold"
            autoFocus
          />
        </Field>

        <Field label="Motivo del movimiento (R39)">
          <Select value={reason} onChange={(e) => setReason(e.target.value)}>
            {isEntry ? (
              <>
                <option value="cambio">Fondo adicional / feria para cambio</option>
                <option value="ajuste">Ajuste de caja</option>
                <option value="deposito">Depósito manual</option>
              </>
            ) : (
              <>
                <option value="retiro">Retiro parcial a caja fuerte / banco</option>
                <option value="pago">Pago de mercancía / proveedor</option>
                <option value="ajuste">Ajuste de caja</option>
              </>
            )}
          </Select>
        </Field>

        <Field label="Detalle / Referencia" hint="Opcional">
          <Input
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Comprobante o persona que recibe"
          />
        </Field>
      </div>
    </Modal>
  );
}
