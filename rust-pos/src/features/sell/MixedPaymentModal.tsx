import { useEffect, useId, useMemo, useState } from "react";
import { Banknote, CreditCard, HandCoins, Smartphone, Trash2 } from "lucide-react";
import type { Customer } from "../../bindings";
import type { PaymentPart } from "../../api";
import { money, parseMoney } from "../../lib/format";
import { Button, Field, Input, Modal, Select, cn } from "../../components/ui";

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
  const cashInputId = useId();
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
  const availableMethods = METHODS.filter((m) => !usedMethods.has(m.id));
  const quickCashCols =
    quickCash.length <= 1
      ? "grid-cols-1"
      : quickCash.length === 2
        ? "grid-cols-2"
        : quickCash.length === 3
          ? "grid-cols-3"
          : quickCash.length === 4
            ? "grid-cols-2 sm:grid-cols-4"
            : "grid-cols-3 sm:grid-cols-5";

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Cobro de venta"
      subtitle={`Total a cubrir: ${money(totalCents)}`}
      footer={
        <div className="flex items-center justify-between gap-4">
          <div className="min-w-0">
            <div className="text-xs font-semibold uppercase tracking-wider text-muted">
              {hasCash ? "Cambio a entregar" : "Estado del cobro"}
            </div>
            <div
              className={cn(
                "mt-1 text-2xl font-bold leading-none tracking-tight tabular-nums",
                hasCash && changeCents > 0
                  ? "text-good"
                  : !hasCash && remainingCents > 0
                    ? "text-danger"
                    : "text-paper",
              )}
            >
              {hasCash ? money(changeCents) : remainingCents === 0 ? "Completo" : `Resta ${money(remainingCents)}`}
            </div>
          </div>
          <Button
            size="md"
            onClick={() => void confirm()}
            disabled={saving || Boolean(problem)}
            className="h-12 shrink-0 min-w-44 px-6 text-[15px] tabular-nums"
          >
            {saving ? "Registrando…" : `Cobrar ${money(totalCents)}`}
          </Button>
        </div>
      }
    >
      <div className="space-y-5">
        {/* Desglose de pagos */}
        <div className="space-y-2">
          {payments.map((p, index) => {
            const methodDef = METHODS.find((m) => m.id === p.method) ?? METHODS[0];
            const Icon = methodDef.icon;
            return (
              <div
                key={p.method}
                className="flex items-center justify-between gap-3 rounded-xl border border-line bg-ink/40 px-4 py-3"
              >
                <div className="flex items-center gap-2.5">
                  <Icon size={16} className="shrink-0 text-lime" />
                  <span className="text-sm font-semibold text-paper">{methodDef.label}</span>
                </div>
                <div className="flex items-center gap-2">
                  {p.method === "efectivo" ? (
                    <span className="text-base font-bold tabular-nums text-paper">
                      {money(neededCashCents)}
                    </span>
                  ) : (
                    <Input
                      value={p.text}
                      onChange={(e) => updateAmount(index, e.target.value)}
                      inputMode="decimal"
                      aria-label={`Monto en ${methodDef.label}`}
                      className="h-9 w-36 text-right text-sm font-semibold tabular-nums sm:w-40"
                    />
                  )}
                  {payments.length > 1 && (
                    <button
                      type="button"
                      onClick={() => removePaymentPart(index)}
                      aria-label={`Quitar ${methodDef.label}`}
                      className="grid h-9 w-9 shrink-0 place-items-center rounded-lg text-muted transition-colors hover:bg-surface hover:text-danger"
                    >
                      <Trash2 size={16} />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {/* Otras formas de pago, una vez cada una */}
        {availableMethods.length > 0 && (
          <div className="space-y-2">
            <div className="text-xs font-semibold uppercase tracking-wider text-muted">
              Agregar forma de pago
            </div>
            <div className="flex flex-wrap gap-2">
              {availableMethods.map(({ id, label, icon: Icon }) => (
                <Button
                  key={id}
                  variant="secondary"
                  size="sm"
                  onClick={() => addPaymentPart(id)}
                  className="h-10 min-w-[calc(50%-0.25rem)] flex-1 justify-center gap-2 px-3 sm:min-w-0"
                >
                  <Icon size={15} className="shrink-0 text-muted" />
                  <span>{label}</span>
                </Button>
              ))}
            </div>
          </div>
        )}

        {/* Efectivo recibido */}
        {hasCash && (
          <div className="space-y-3 rounded-xl border border-line bg-ink/40 p-4">
            <div>
              <label
                htmlFor={cashInputId}
                className="mb-1.5 block text-xs font-semibold uppercase tracking-wider text-muted"
              >
                Efectivo recibido en mano
              </label>
              <div className="relative">
                <span
                  aria-hidden="true"
                  className="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-lg font-semibold text-muted"
                >
                  $
                </span>
                <Input
                  id={cashInputId}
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
                  className="h-12 pl-9 pr-4 text-xl font-bold tabular-nums"
                />
              </div>
            </div>
            <div className={cn("grid gap-2", quickCashCols)}>
              {quickCash.map((amt) => {
                const selected = cashPaid === amt;
                return (
                  <button
                    key={amt}
                    type="button"
                    aria-pressed={selected}
                    onClick={() => {
                      setCashTouched(true);
                      setCashGiven(toText(amt));
                    }}
                    className={cn(
                      "inline-flex h-10 min-w-0 items-center justify-center rounded-lg border px-2 text-xs font-semibold tabular-nums transition-all duration-150 active:scale-[0.98]",
                      selected
                        ? "border-paper bg-paper text-surface hover:bg-paper/90"
                        : "border-control-line bg-surface text-paper hover:bg-line-soft",
                    )}
                  >
                    {money(amt)}
                  </button>
                );
              })}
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
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-4 py-3 text-xs text-danger">
            {error || problem}
          </div>
        )}
      </div>
    </Modal>
  );
}
