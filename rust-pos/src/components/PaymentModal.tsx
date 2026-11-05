import { useEffect, useMemo, useState } from "react";
import { Banknote, CreditCard, HandCoins, Smartphone, UserRound } from "lucide-react";
import { money, parseMoney } from "../lib/format";
import type { Customer } from "../bindings";
import { Badge, Button, Field, Input, Modal, Select } from "./ui";

const METHODS = [
  { id: "efectivo", label: "Efectivo", icon: Banknote },
  { id: "tarjeta", label: "Tarjeta", icon: CreditCard },
  { id: "transferencia", label: "Transferencia", icon: Smartphone },
  { id: "fiado", label: "Fiado", icon: HandCoins },
] as const;

const roundUp = (cents: number, step: number) =>
  Math.max(step, Math.ceil(cents / step) * step);

export function PaymentModal({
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
    method: string;
    paidCents: number;
    customerId: string | null;
    note: string;
  }) => Promise<void>;
}) {
  const [method, setMethod] = useState("efectivo");
  const [cash, setCash] = useState("");
  const [customerId, setCustomerId] = useState("");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setMethod("efectivo");
    setCash((totalCents / 100).toFixed(2));
    setCustomerId("");
    setNote("");
    setError("");
  }, [open, totalCents]);

  const paid = method === "efectivo" ? parseMoney(cash) : totalCents;
  const change = method === "efectivo" ? Math.max(0, paid - totalCents) : 0;

  const quickAmounts = useMemo(() => {
    const values = [
      totalCents,
      roundUp(totalCents, 5000),
      roundUp(totalCents, 10000),
      roundUp(totalCents, 20000),
      roundUp(totalCents, 50000),
    ];
    return Array.from(new Set(values)).slice(0, 5);
  }, [totalCents]);

  const confirm = async () => {
    if (method === "efectivo" && paid < totalCents) {
      setError("El efectivo recibido no alcanza.");
      return;
    }
    if (method === "fiado" && !customerId) {
      setError("Elige el cliente del fiado.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await onConfirm({
        method,
        paidCents: method === "efectivo" ? paid : totalCents,
        customerId: method === "fiado" ? customerId : null,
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
      title="Cobrar"
      subtitle={`Total ${money(totalCents)}`}
      footer={
        <div className="flex items-center gap-3">
          <div className="flex-1">
            <div className="text-[10px] font-semibold uppercase tracking-wider text-muted">
              {method === "efectivo" ? "Cambio" : "A cobrar"}
            </div>
            <div className="text-2xl font-semibold tracking-tight">
              {money(method === "efectivo" ? change : totalCents)}
            </div>
          </div>
          <Button size="lg" onClick={confirm} disabled={saving} className="min-w-40">
            {saving ? "Cobrando…" : "Confirmar"}
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        <div className="grid grid-cols-2 gap-2">
          {METHODS.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              onClick={() => {
                setMethod(id);
                setError("");
                if (id === "efectivo") setCash((totalCents / 100).toFixed(2));
              }}
              className={`flex items-center gap-2.5 rounded-xl border px-3.5 py-3 text-left transition-colors ${
                method === id
                  ? "border-lime/60 bg-lime/10 text-paper"
                  : "border-line bg-ink text-muted hover:border-line hover:text-paper"
              }`}
            >
              <Icon size={18} className={method === id ? "text-lime" : ""} />
              <span className="text-sm font-semibold">{label}</span>
            </button>
          ))}
        </div>

        {method === "efectivo" && (
          <div className="space-y-2">
            <Field label="Efectivo recibido">
              <Input
                value={cash}
                onChange={(event) => setCash(event.target.value)}
                inputMode="decimal"
                className="h-14 text-2xl font-semibold"
                autoFocus
              />
            </Field>
            <div className="grid grid-cols-3 gap-2">
              {quickAmounts.map((amount) => (
                <Button
                  key={amount}
                  variant="secondary"
                  size="sm"
                  onClick={() => setCash((amount / 100).toFixed(2))}
                >
                  {money(amount)}
                </Button>
              ))}
            </div>
          </div>
        )}

        {method === "fiado" && (
          <div className="space-y-2">
            <Field label="Cliente">
              <Select
                value={customerId}
                onChange={(event) => setCustomerId(event.target.value)}
              >
                <option value="">Elige un cliente…</option>
                {customers.map((customer) => (
                  <option key={customer.id} value={customer.id}>
                    {customer.name}
                    {customer.balance_cents > 0
                      ? ` — debe ${money(customer.balance_cents)}`
                      : ""}
                  </option>
                ))}
              </Select>
            </Field>
            <div className="flex items-center gap-2 rounded-xl border border-warn/20 bg-warn/5 px-3 py-2.5 text-xs text-warn">
              <UserRound size={14} />
              La venta se suma a la deuda del cliente.
            </div>
          </div>
        )}

        {(method === "tarjeta" || method === "transferencia") && (
          <div className="flex items-center gap-2 rounded-xl border border-line bg-ink px-3 py-3 text-xs text-muted">
            <Badge tone="info">Sin terminal</Badge>
            Se registra el cobro; la terminal o el banco se manejan aparte.
          </div>
        )}

        <Field label="Nota (opcional)">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Ej. cliente pidió factura"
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
