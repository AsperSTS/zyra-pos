import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  BadgeCheck,
  CalendarClock,
  HandCoins,
  Plus,
  Wallet,
} from "lucide-react";
import { api } from "../api";
import { dateTime, money, parseMoney, paymentLabel } from "../lib/format";
import type { Customer, Loan, LoanDetail, LoanStatus, LoanTotals } from "../bindings";
import {
  Badge,
  Button,

  Empty,
  Field,
  Input,
  Modal,
  Select,
  Spinner,
  cn,
  useToast,
} from "../components/ui";

const STATUS: Record<LoanStatus, { label: string; tone: "lime" | "danger" | "muted" }> = {
  vigente: { label: "Vigente", tone: "lime" },
  vencido: { label: "Vencido", tone: "danger" },
  liquidado: { label: "Liquidado", tone: "muted" },
};

const dueLabel = (due: number | null) =>
  due ? `Vence ${new Date(due).toLocaleDateString("es-MX", { day: "numeric", month: "short" })}` : "Sin fecha de vencimiento";

/// Préstamos de dinero a clientes: saldo, abonos y vencimiento.
/// No son fiados: un fiado es mercancía a crédito; un préstamo es dinero entregado.
export function Loans({
  customers,
  reload,
}: {
  customers: Customer[];
  reload: () => Promise<void>;
}) {
  const notify = useToast();
  const [loans, setLoans] = useState<Loan[]>([]);
  const [totals, setTotals] = useState<LoanTotals | null>(null);
  const [loading, setLoading] = useState(true);
  const [newOpen, setNewOpen] = useState(false);
  const [detailId, setDetailId] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [list, summary] = await Promise.all([api.listLoans(), api.loanTotals()]);
      setLoans(list);
      setTotals(summary);
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    void load();
    // Los préstamos de otros equipos llegan por sincronización.
    const unlisten = listen("data-changed", () => void load());
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [load]);

  const afterChange = async () => {
    await load();
    await reload();
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-4 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-base font-semibold tracking-tight">Préstamos</h2>
            <p className="text-xs text-muted">Dinero prestado a clientes, con abonos y fecha de pago.</p>
          </div>
          <Button onClick={() => setNewOpen(true)}>
            <Plus size={14} /> Nuevo préstamo
          </Button>
        </div>
        {totals && (
          <div className="mt-4 grid grid-cols-3 gap-2">
            <div className="rounded-2xl border border-line bg-card px-3 py-3">
              <div className="text-[10px] font-bold uppercase tracking-wider text-muted">Por cobrar</div>
              <div className="mt-1 font-mono text-base font-bold text-hot-lime">
                {money(totals.outstanding_cents)}
              </div>
            </div>
            <div className="rounded-2xl border border-line bg-card px-3 py-3">
              <div className="text-[10px] font-bold uppercase tracking-wider text-muted">Vigentes</div>
              <div className="mt-1 font-mono text-base font-bold">{totals.active}</div>
            </div>
            <div
              className={cn(
                "rounded-2xl border px-3 py-3",
                totals.overdue > 0 ? "border-hot-red/60 bg-hot-red/10" : "border-line bg-card",
              )}
            >
              <div className="text-[10px] font-bold uppercase tracking-wider text-muted">Vencidos</div>
              <div
                className={cn(
                  "mt-1 font-mono text-base font-bold",
                  totals.overdue > 0 && "text-hot-red",
                )}
              >
                {totals.overdue}
              </div>
            </div>
          </div>
        )}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {loading ? (
          <div className="grid place-items-center py-12">
            <Spinner />
          </div>
        ) : loans.length === 0 ? (
          <Empty
            icon={<HandCoins size={20} />}
            title="Sin préstamos"
            hint="Registra dinero prestado a un cliente para darle seguimiento."
          />
        ) : (
          <div className="space-y-2">
            {loans.map((loan) => (
              <button
                key={loan.id}
                onClick={() => setDetailId(loan.id)}
                className={cn(
                  "w-full rounded-2xl border bg-card px-4 py-3 text-left transition-colors hover:border-lime/40",
                  loan.status === "vencido" ? "border-hot-red/60" : "border-line",
                )}
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <div className="truncate text-sm font-bold">{loan.customer_name}</div>
                    <div className="mt-0.5 flex items-center gap-1 text-[11px] text-muted">
                      <CalendarClock size={11} /> {dueLabel(loan.due_at)}
                      {loan.from_cash && <span className="ml-1">· de caja</span>}
                    </div>
                  </div>
                  <Badge tone={STATUS[loan.status].tone}>
                    {loan.status === "vencido" && <AlertTriangle size={10} />}
                    {loan.status === "liquidado" && <BadgeCheck size={10} />}
                    {STATUS[loan.status].label}
                  </Badge>
                </div>
                <div className="mt-3 flex items-end justify-between gap-3">
                  <div>
                    <div className="text-[10px] uppercase tracking-wider text-muted">Saldo</div>
                    <div className="font-mono text-lg font-bold">{money(loan.balance_cents)}</div>
                  </div>
                  <div className="text-right text-[11px] text-muted">
                    de {money(loan.amount_cents)}
                  </div>
                </div>
                <div className="mt-2 h-2 overflow-hidden rounded-full bg-ink">
                  <div
                    className={cn(
                      "h-full rounded-full transition-all",
                      loan.status === "vencido" ? "bg-hot-red" : "bg-hot-lime",
                    )}
                    style={{ width: `${loan.progress_pct}%` }}
                  />
                </div>
              </button>
            ))}
          </div>
        )}
      </div>

      <NewLoanModal
        open={newOpen}
        customers={customers}
        onClose={() => setNewOpen(false)}
        onSaved={async () => {
          setNewOpen(false);
          await afterChange();
        }}
      />
      <LoanDetailModal
        loanId={detailId}
        onClose={() => setDetailId(null)}
        onChanged={afterChange}
      />
    </div>
  );
}

function NewLoanModal({
  open,
  customers,
  onClose,
  onSaved,
}: {
  open: boolean;
  customers: Customer[];
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const notify = useToast();
  const [customerId, setCustomerId] = useState("");
  const [amount, setAmount] = useState("");
  const [due, setDue] = useState("");
  const [note, setNote] = useState("");
  const [fromCash, setFromCash] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setCustomerId(customers[0]?.id ?? "");
    setAmount("");
    setDue("");
    setNote("");
    setFromCash(true);
    setError("");
  }, [open, customers]);

  const submit = async () => {
    const cents = parseMoney(amount);
    if (!customerId) return setError("Elige a quién le prestas.");
    if (cents <= 0) return setError("El monto debe ser mayor que cero.");
    setSaving(true);
    setError("");
    try {
      await api.grantLoan({
        customerId,
        amountCents: cents,
        dueAt: due ? new Date(`${due}T23:59:59`).getTime() : null,
        note: note.trim(),
        fromCash,
      });
      notify(`Préstamo de ${money(cents)} registrado`);
      await onSaved();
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
      title="Nuevo préstamo"
      subtitle="Dinero entregado a un cliente, con fecha de pago"
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Guardando…" : "Registrar préstamo"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Cliente">
          <Select value={customerId} onChange={(event) => setCustomerId(event.target.value)}>
            {customers.length === 0 && <option value="">Primero agrega un cliente</option>}
            {customers.map((customer) => (
              <option key={customer.id} value={customer.id}>
                {customer.name}
              </option>
            ))}
          </Select>
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Monto prestado">
            <Input
              inputMode="decimal"
              placeholder="0.00"
              value={amount}
              onChange={(event) => setAmount(event.target.value)}
            />
          </Field>
          <Field label="Fecha de pago" hint="Opcional">
            <Input type="date" value={due} onChange={(event) => setDue(event.target.value)} />
          </Field>
        </div>
        <Field label="Nota" hint="Opcional">
          <Input
            placeholder="Para qué es el préstamo"
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
        </Field>
        <label className="flex items-center gap-3 rounded-xl border border-line bg-ink px-3 py-2.5 text-[12px]">
          <input
            type="checkbox"
            checked={fromCash}
            onChange={(event) => setFromCash(event.target.checked)}
            className="h-4 w-4 accent-lime"
          />
          <span>
            <span className="font-semibold">Sale de la caja de este equipo</span>
            <span className="block text-[11px] text-muted">
              Requiere caja abierta y resta el dinero del efectivo.
            </span>
          </span>
        </label>
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}

function LoanDetailModal({
  loanId,
  onClose,
  onChanged,
}: {
  loanId: string | null;
  onClose: () => void;
  onChanged: () => Promise<void>;
}) {
  const [detail, setDetail] = useState<LoanDetail | null>(null);
  const [paying, setPaying] = useState(false);

  const load = useCallback(async () => {
    if (!loanId) return;
    setDetail(await api.loanDetail(loanId));
  }, [loanId]);

  useEffect(() => {
    setDetail(null);
    if (loanId) void load();
  }, [loanId, load]);

  const payments = detail?.payments ?? [];

  return (
    <Modal
      open={loanId !== null}
      onClose={onClose}
      title={detail?.customer_name ?? "Préstamo"}
      subtitle={detail ? `Prestado el ${dateTime(detail.created_at)}` : undefined}
      footer={
        detail && detail.status !== "liquidado" ? (
          <Button className="w-full" onClick={() => setPaying(true)}>
            <Wallet size={14} /> Registrar abono
          </Button>
        ) : undefined
      }
    >
      {!detail ? (
        <div className="grid place-items-center py-10">
          <Spinner />
        </div>
      ) : (
        <div className="space-y-4">
          <div className="grid grid-cols-3 gap-2">
            <div className="rounded-xl border border-line bg-card px-3 py-2.5">
              <div className="text-[10px] uppercase tracking-wider text-muted">Prestado</div>
              <div className="font-mono text-sm font-bold">{money(detail.amount_cents)}</div>
            </div>
            <div className="rounded-xl border border-line bg-card px-3 py-2.5">
              <div className="text-[10px] uppercase tracking-wider text-muted">Pagado</div>
              <div className="font-mono text-sm font-bold">{money(detail.paid_cents)}</div>
            </div>
            <div className="rounded-xl border border-line bg-card px-3 py-2.5">
              <div className="text-[10px] uppercase tracking-wider text-muted">Saldo</div>
              <div className="font-mono text-sm font-bold text-hot-lime">
                {money(detail.balance_cents)}
              </div>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2 text-[12px] text-muted">
            <Badge tone={STATUS[detail.status].tone}>{STATUS[detail.status].label}</Badge>
            {dueLabel(detail.due_at)}
          </div>
          {detail.note && <p className="text-[12px] text-muted">{detail.note}</p>}
          <div>
            <div className="mb-2 text-[11px] font-bold uppercase tracking-wider text-muted">Abonos</div>
            {payments.length === 0 ? (
              <p className="text-[12px] text-muted">Aún no hay abonos.</p>
            ) : (
              <div className="divide-y divide-line rounded-xl border border-line">
                {payments.map((payment) => (
                  <div key={payment.id} className="flex items-center justify-between px-3 py-2.5 text-[12px]">
                    <span className="text-muted">
                      {dateTime(payment.created_at)} · {paymentLabel(payment.method)}
                    </span>
                    <span className="font-mono font-bold text-hot-lime">
                      +{money(payment.amount_cents)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
      {detail && (
        <PaymentDialog
          loan={detail}
          open={paying}
          onClose={() => setPaying(false)}
          onSaved={async () => {
            setPaying(false);
            await load();
            await onChanged();
          }}
        />
      )}
    </Modal>
  );
}

function PaymentDialog({
  loan,
  open,
  onClose,
  onSaved,
}: {
  loan: LoanDetail;
  open: boolean;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const notify = useToast();
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState("efectivo");
  const [toCash, setToCash] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setAmount("");
    setMethod("efectivo");
    setToCash(true);
    setError("");
  }, [open]);

  const submit = async () => {
    const cents = parseMoney(amount);
    if (cents <= 0) return setError("El abono debe ser mayor que cero.");
    if (cents > loan.balance_cents) {
      return setError(`El abono no puede pasar del saldo (${money(loan.balance_cents)}).`);
    }
    setSaving(true);
    setError("");
    try {
      await api.addLoanPayment({
        loanId: loan.id,
        amountCents: cents,
        method,
        note: "",
        toCash,
      });
      notify(`Abono de ${money(cents)} registrado`);
      await onSaved();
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
      title="Registrar abono"
      subtitle={`Saldo pendiente ${money(loan.balance_cents)}`}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Guardando…" : "Registrar abono"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <div className="grid grid-cols-2 gap-3">
          <Field label="Monto">
            <Input
              inputMode="decimal"
              placeholder="0.00"
              value={amount}
              onChange={(event) => setAmount(event.target.value)}
            />
          </Field>
          <Field label="Forma de pago">
            <Select value={method} onChange={(event) => setMethod(event.target.value)}>
              <option value="efectivo">Efectivo</option>
              <option value="tarjeta">Tarjeta</option>
              <option value="transferencia">Transferencia</option>
            </Select>
          </Field>
        </div>
        <label className="flex items-center gap-3 rounded-xl border border-line bg-ink px-3 py-2.5 text-[12px]">
          <input
            type="checkbox"
            checked={toCash}
            onChange={(event) => setToCash(event.target.checked)}
            className="h-4 w-4 accent-lime"
          />
          <span>
            <span className="font-semibold">Entra a la caja de este equipo</span>
            <span className="block text-[11px] text-muted">Requiere caja abierta.</span>
          </span>
        </label>
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}
