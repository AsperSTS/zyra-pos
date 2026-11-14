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

const BILLS = [5000, 10000, 20000, 50000];

const toText = (cents: number) => (cents / 100).toFixed(2);

export interface PaymentRow {
  method: string;
  /** Texto tal como lo escribe el cajero; se convierte a centavos sin flotantes. */
  text: string;
  reference: string;
}

/**
 * Resumen del cobro con la misma regla que `ops::sales::parse_payments`: lo que no es efectivo
 * no pasa del total y el efectivo cubre el resto. El renglón de efectivo no se captura: es lo
 * que falta.
 */
export function summarizePayments(rows: PaymentRow[], totalCents: number, cashGivenCents: number) {
  const nonCashCents = rows
    .filter((r) => r.method !== "efectivo")
    .reduce((sum, r) => sum + parseMoney(r.text), 0);
  const hasCash = rows.some((r) => r.method === "efectivo");
  const neededCashCents = Math.max(0, totalCents - nonCashCents);
  const coveredCents = nonCashCents + (hasCash ? neededCashCents : 0);
  const remainingCents = Math.max(0, totalCents - coveredCents);
  const changeCents = hasCash ? Math.max(0, cashGivenCents - neededCashCents) : 0;
  let problem = "";
  if (rows.some((r) => r.method !== "efectivo" && parseMoney(r.text) <= 0)) {
    problem = "Cada forma de pago debe tener un monto mayor que cero.";
  } else if (nonCashCents > totalCents) {
    problem = "Tarjeta, transferencia y fiado no pueden pasar del total.";
  } else if (hasCash && neededCashCents === 0) {
    problem = "El efectivo ya no hace falta: quite el renglón de efectivo.";
  } else if (remainingCents > 0) {
    problem = `Falta cubrir ${money(remainingCents)}.`;
  } else if (hasCash && cashGivenCents < neededCashCents) {
    problem = `El efectivo recibido no alcanza: faltan ${money(neededCashCents - cashGivenCents)}.`;
  }
  return { nonCashCents, hasCash, neededCashCents, remainingCents, changeCents, problem };
}

export function MixedPaymentModal({
  open,
  onClose,
  totalCents,
  customers,
  cartCustomerId = null,
  onConfirm,
}: {
  open: boolean;
  onClose: () => void;
  totalCents: number;
  customers: Customer[];
  /** Cliente ya elegido en el carrito: es el del fiado y su total ya trae su precio especial. */
  cartCustomerId?: string | null;
  onConfirm: (data: {
    payments: PaymentPart[];
    paidCents: number;
    customerId: string | null;
    note: string;
  }) => Promise<void>;
}) {
  const [payments, setPayments] = useState<PaymentRow[]>([]);
  const [cashGiven, setCashGiven] = useState("");
  const [cashTouched, setCashTouched] = useState(false);
  const [customerId, setCustomerId] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setPayments([{ method: "efectivo", text: "", reference: "" }]);
    setCashGiven(toText(totalCents));
    setCashTouched(false);
    setCustomerId(cartCustomerId ?? "");
    setError("");
  }, [open, totalCents, cartCustomerId]);

  const cashPaid = parseMoney(cashGiven);
  const summary = useMemo(
    () => summarizePayments(payments, totalCents, cashPaid),
    [payments, totalCents, cashPaid],
  );
  const { hasCash, neededCashCents, remainingCents, changeCents, problem } = summary;
  const hasFiado = payments.some((p) => p.method === "fiado");
  const usedMethods = new Set(payments.map((p) => p.method));

  // Mientras el cajero no escriba lo recibido, se propone lo exacto que falta en efectivo.
  useEffect(() => {
    if (open && hasCash && !cashTouched) setCashGiven(toText(neededCashCents));
  }, [open, hasCash, cashTouched, neededCashCents]);

  const addPaymentPart = (method: string) => {
    if (usedMethods.has(method)) return;
    const amount = method === "efectivo" ? "" : toText(hasCash ? neededCashCents : remainingCents);
    // Si la nueva forma cubre todo lo que faltaba en efectivo, el efectivo ya no hace falta:
    // pagar todo con tarjeta o a fiado es un clic. Para dividir, se vuelve a agregar efectivo.
    setPayments((prev) => [
      ...prev.filter((p) => method === "efectivo" || p.method !== "efectivo"),
      { method, text: amount, reference: "" },
    ]);
  };

  const removePaymentPart = (index: number) => {
    setPayments((prev) => prev.filter((_, idx) => idx !== index));
  };

  const updateAmount = (index: number, text: string) => {
    setPayments((prev) => prev.map((p, idx) => (idx === index ? { ...p, text } : p)));
  };

  const confirm = async () => {
    if (problem) {
      setError(problem);
      return;
    }
    if (hasFiado && !customerId) {
      setError("Seleccione un cliente para la parte a fiado.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      // El efectivo va como lo recibido en mano: el núcleo calcula el cambio y la caja lo
      // descuenta del esperado (R23, B29).
      const parts: PaymentPart[] = payments.map((p) => ({
        method: p.method,
        amountCents: p.method === "efectivo" ? cashPaid : parseMoney(p.text),
        reference: p.reference.trim() || null,
      }));
      await onConfirm({
        payments: parts,
        paidCents: parts.reduce((sum, p) => sum + p.amountCents, 0),
        customerId: hasFiado ? customerId : null,
        note: "",
      });
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  const quickCash = [neededCashCents, ...BILLS.filter((b) => b > neededCashCents)].slice(0, 5);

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
              {hasCash ? "Cambio a entregar" : "Estado del cobro"}
            </div>
            <div className="text-2xl font-bold tracking-tight text-paper tabular-nums">
              {hasCash ? money(changeCents) : remainingCents === 0 ? "Completo" : `Resta ${money(remainingCents)}`}
            </div>
          </div>
          <Button
            size="lg"
            onClick={() => void confirm()}
            disabled={saving || Boolean(problem)}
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
              <div key={p.method} className="flex items-center gap-2 rounded-xl border border-line bg-card p-2.5">
                <div className="flex items-center gap-2 min-w-32">
                  <Icon size={16} className="text-lime" />
                  <span className="text-xs font-semibold">{methodDef.label}</span>
                </div>
                {p.method === "efectivo" ? (
                  <div className="flex h-9 flex-1 items-center px-3 text-sm font-semibold tabular-nums text-paper">
                    {money(neededCashCents)}
                  </div>
                ) : (
                  <Input
                    value={p.text}
                    onChange={(e) => updateAmount(index, e.target.value)}
                    inputMode="decimal"
                    aria-label={`Monto en ${methodDef.label}`}
                    className="h-9 text-sm tabular-nums"
                  />
                )}
                {payments.length > 1 && (
                  <button
                    type="button"
                    onClick={() => removePaymentPart(index)}
                    aria-label={`Quitar ${methodDef.label}`}
                    className="grid h-9 w-9 shrink-0 place-items-center rounded-lg text-muted hover:text-danger"
                  >
                    <Trash2 size={16} />
                  </button>
                )}
              </div>
            );
          })}
        </div>

        {/* Otras formas de pago, una vez cada una */}
        <div className="flex flex-wrap gap-1.5 pt-1">
          <span className="text-xs text-muted self-center mr-1">Agregar:</span>
          {METHODS.filter((m) => !usedMethods.has(m.id)).map(({ id, label, icon: Icon }) => (
            <Button key={id} variant="secondary" size="sm" onClick={() => addPaymentPart(id)}>
              <Plus size={13} /> <Icon size={13} /> {label}
            </Button>
          ))}
        </div>

        {/* Efectivo recibido */}
        {hasCash && (
          <div className="space-y-2 rounded-xl border border-line bg-card/60 p-3">
            <Field label="Efectivo recibido en mano">
              <Input
                value={cashGiven}
                onChange={(e) => {
                  setCashTouched(true);
                  setCashGiven(e.target.value);
                }}
                onFocus={(e) => e.currentTarget.select()}
                onKeyDown={(e) => {
                  // Enter cobra, como en la caja de Eleventa.
                  if (e.key === "Enter" && !saving) {
                    e.preventDefault();
                    void confirm();
                  }
                }}
                autoFocus
                inputMode="decimal"
                className="h-12 text-xl font-bold tabular-nums"
              />
            </Field>
            <div className="grid grid-cols-3 gap-2 sm:grid-cols-5">
              {quickCash.map((amt) => (
                <Button
                  key={amt}
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    setCashTouched(true);
                    setCashGiven(toText(amt));
                  }}
                  className="min-w-0 px-1 text-xs tabular-nums"
                >
                  {money(amt)}
                </Button>
              ))}
            </div>
          </div>
        )}

        {/* Selección de cliente para fiado (R27) */}
        {hasFiado && (
          <Field label="Cliente responsable del fiado">
            <Select
              value={customerId}
              onChange={(e) => setCustomerId(e.target.value)}
              // El total ya se cotizó para el cliente del carrito: se cambia desde el carrito.
              disabled={Boolean(cartCustomerId)}
            >
              <option value="">Seleccione el cliente…</option>
              {customers.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} {c.balance_cents > 0 ? `(Deuda: ${money(c.balance_cents)})` : ""}
                </option>
              ))}
            </Select>
          </Field>
        )}

        {(error || (problem && !saving)) && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-danger">
            {error || problem}
          </div>
        )}
      </div>
    </Modal>
  );
}
