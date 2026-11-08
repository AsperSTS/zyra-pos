import { useState } from "react";
import { Wallet } from "lucide-react";
import { api } from "../../api";
import { money, parseMoney } from "../../lib/format";
import { paymentSchema } from "../../schemas";
import type { Customer } from "../../bindings";
import { Button, Field, Input, Modal, Select, useToast } from "../../components/ui";

interface PaymentModalProps {
  customer: Customer | null;
  onClose: () => void;
  onSaved: () => void;
}

export function PaymentModal({ customer, onClose, onSaved }: PaymentModalProps) {
  const notify = useToast();
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState("efectivo");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  if (!customer) return null;

  const balance = customer.balance_cents;
  const isOverpaid = balance < 0;
  const debt = Math.max(0, balance);

  const handleSubmit = async () => {
    const cents = parseMoney(amount);
    const validation = paymentSchema.safeParse({
      customerId: customer.id,
      amountCents: cents,
      method,
    });
    if (!validation.success) {
      setError(validation.error);
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.addPayment({
        customerId: customer.id,
        amountCents: cents,
        method,
        note: note.trim(),
      });
      notify(`Abono de ${money(cents)} registrado correctamente`);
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
      open={Boolean(customer)}
      onClose={onClose}
      title="Registrar abono"
      subtitle={customer.name}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={handleSubmit} disabled={saving}>
            {saving ? "Registrando…" : "Registrar abono"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3.5">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {/* Estado de saldo actual */}
        <div className={`flex items-center justify-between rounded-xl border p-3.5 ${
          isOverpaid
            ? "border-lime/30 bg-lime/10 text-lime"
            : debt > 0
              ? "border-warn/30 bg-warn/10 text-warn"
              : "border-line bg-card text-muted"
        }`}>
          <span className="flex items-center gap-2 text-xs font-semibold">
            <Wallet size={15} />
            {isOverpaid ? "Saldo a favor actual" : "Deuda actual"}
          </span>
          <span className="text-lg font-bold tabular-nums">
            {isOverpaid ? money(Math.abs(balance)) : money(debt)}
          </span>
        </div>

        <Field label="Monto del abono ($)">
          <Input
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            placeholder={debt > 0 ? (debt / 100).toFixed(2) : "0.00"}
            inputMode="decimal"
            className="h-12 text-xl font-bold"
            autoFocus
          />
        </Field>

        <Field label="Método de pago">
          <Select value={method} onChange={(e) => setMethod(e.target.value)}>
            <option value="efectivo">Efectivo (entra a caja)</option>
            <option value="transferencia">Transferencia electrónica</option>
            <option value="tarjeta">Tarjeta débito / crédito</option>
          </Select>
        </Field>

        <Field label="Nota / Recibo" hint="Opcional">
          <Input
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Abono semanal, recibo 123"
          />
        </Field>
      </div>
    </Modal>
  );
}
