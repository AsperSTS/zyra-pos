import { useEffect, useMemo, useState } from "react";
import { Banknote, CreditCard, HandCoins, Plus, Smartphone, Trash2 } from "lucide-react";
import type { Customer } from "../../bindings";
import type { PaymentPart } from "../../api";
import { money, parseMoney } from "../../lib/format";
import { Button, Field, Input, Modal, Select } from "../../components/ui";

const METHODS = [
  { id: "efectivo", label: "Efectivo", icon: Banknote },
  { id: "tarjeta", label: "Tarjeta", icon: CreditCard },
  { id: "transferencia", label: "Transferencia", icon: Smartphone },
  { id: "fiado", label: "Fiado", icon: HandCoins },
] as const;

export function MixedPaymentModal({
  open,
  onClose,
  totalCents,
  customers,
  onConfirm,
}: {
  open: boolean;
  onClose: () => void;
  totalCents: number;
  customers: Customer[];
  onConfirm: (data: {
    payments: PaymentPart[];
    paidCents: number;
    customerId: string | null;
    note: string;
  }) => Promise<void>;
}) {
  const [payments, setPayments] = useState<{ method: string; amountCents: number; reference: string }[]>([]);
  const [cashGiven, setCashGiven] = useState("");
  const [customerId, setCustomerId] = useState("");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setPayments([{ method: "efectivo", amountCents: totalCents, reference: "" }]);
    setCashGiven((totalCents / 100).toFixed(2));
    setCustomerId("");
    setNote("");
    setError("");
  }, [open, totalCents]);

  const allocatedCents = useMemo(
    () => payments.reduce((sum, p) => sum + p.amountCents, 0),
    [payments],
  );

  const remainingCents = Math.max(0, totalCents - allocatedCents);

  const cashPayment = payments.find((p) => p.method === "efectivo");
  const cashAmount = cashPayment?.amountCents ?? 0;
  const cashPaid = cashPayment ? parseMoney(cashGiven) : 0;
  const changeCents = cashPayment ? Math.max(0, cashPaid - cashAmount) : 0;

  const hasFiado = payments.some((p) => p.method === "fiado");

  const addPaymentPart = (method: string) => {
    if (remainingCents <= 0) return;
    setPayments((prev) => [...prev, { method, amountCents: remainingCents, reference: "" }]);
  };

  const removePaymentPart = (index: number) => {
    setPayments((prev) => prev.filter((_, idx) => idx !== index));
  };

  const updateAmount = (index: number, cents: number) => {
    setPayments((prev) =>
      prev.map((p, idx) => (idx === index ? { ...p, amountCents: Math.max(0, cents) } : p)),
    );
  };

  const confirm = async () => {
    if (allocatedCents < totalCents) {
      setError(`Falta cubrir ${money(totalCents - allocatedCents)}.`);
      return;
    }
    if (cashPayment && cashPaid < cashAmount) {
      setError("El efectivo entregado es menor al monto a pagar en efectivo.");
      return;
    }
    if (hasFiado && !customerId) {
      setError("Seleccione un cliente para la parte a fiado.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      const parts: PaymentPart[] = payments.map((p) => ({
        method: p.method,
        amountCents: p.amountCents,
        reference: p.reference.trim() || null,
      }));
      const totalPaid = parts.reduce((sum, p) => (p.method === "efectivo" ? sum + cashPaid : sum + p.amountCents), 0);
      await onConfirm({
        payments: parts,
        paidCents: totalPaid,
        customerId: hasFiado ? customerId : null,
        note,
      });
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
      title="Cobro de venta"
      subtitle={`Total a cubrir: ${money(totalCents)}`}
      footer={
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-[10px] font-semibold uppercase tracking-wider text-muted">
              {cashPayment ? "Cambio a entregar" : "Estado del cobro"}
            </div>
            <div className="text-2xl font-bold tracking-tight text-paper tabular-nums">
              {cashPayment ? money(changeCents) : remainingCents === 0 ? "Completo" : `Resta ${money(remainingCents)}`}
            </div>
          </div>
          <Button
            size="lg"
            onClick={confirm}
            disabled={saving || allocatedCents < totalCents}
            className="min-w-44"
          >
            {saving ? "Registrando…" : `Cobrar ${money(totalCents)}`}
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        {/* Desglose de pagos */}
        <div className="space-y-2">
          {payments.map((p, index) => {
            const methodDef = METHODS.find((m) => m.id === p.method) ?? METHODS[0];
            const Icon = methodDef.icon;
            return (
              <div key={index} className="flex items-center gap-2 rounded-xl border border-line bg-card p-2.5">
                <div className="flex items-center gap-2 min-w-32">
                  <Icon size={16} className="text-lime" />
                  <span className="text-xs font-semibold">{methodDef.label}</span>
                </div>
                <Input
                  type="number"
                  step="0.01"
                  value={(p.amountCents / 100).toString()}
                  onChange={(e) => updateAmount(index, Math.round(parseFloat(e.target.value || "0") * 100))}
                  className="h-9 text-sm tabular-nums"
                />
                {payments.length > 1 && (
                  <button
                    type="button"
                    onClick={() => removePaymentPart(index)}
                    className="grid h-9 w-9 shrink-0 place-items-center rounded-lg text-muted hover:text-danger"
                  >
                    <Trash2 size={16} />
                  </button>
                )}
              </div>
            );
          })}
        </div>

        {/* Botones para agregar otros métodos de pago si resta saldo */}
        {remainingCents > 0 && (
          <div className="flex flex-wrap gap-1.5 pt-1">
            <span className="text-xs text-muted self-center mr-1">Completar con:</span>
            {METHODS.map(({ id, label, icon: Icon }) => (
              <Button key={id} variant="secondary" size="sm" onClick={() => addPaymentPart(id)}>
                <Plus size={13} /> <Icon size={13} /> {label} ({money(remainingCents)})
              </Button>
            ))}
          </div>
        )}

        {/* Efectivo recibido */}
        {cashPayment && (
          <div className="space-y-2 rounded-xl border border-line bg-card/60 p-3">
            <Field label="Efectivo recibido en mano">
              <Input
                value={cashGiven}
                onChange={(e) => setCashGiven(e.target.value)}
                inputMode="decimal"
                className="h-12 text-xl font-bold tabular-nums"
              />
            </Field>
            <div className="flex gap-2">
              {[cashAmount, 5000, 10000, 20000, 50000].map((amt) => {
                if (amt < cashAmount && amt !== cashAmount) return null;
                return (
                  <Button
                    key={amt}
                    variant="secondary"
                    size="sm"
                    onClick={() => setCashGiven((amt / 100).toFixed(2))}
                    className="flex-1 text-xs"
                  >
                    {money(amt)}
                  </Button>
                );
              })}
            </div>
          </div>
        )}

        {/* Selección de cliente para fiado (R27) */}
        {hasFiado && (
          <Field label="Cliente responsable del fiado">
            <Select value={customerId} onChange={(e) => setCustomerId(e.target.value)}>
              <option value="">Seleccione el cliente…</option>
              {customers.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} {c.balance_cents > 0 ? `(Deuda: ${money(c.balance_cents)})` : ""}
                </option>
              ))}
            </Select>
          </Field>
        )}

        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-danger">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}
