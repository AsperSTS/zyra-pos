import { useEffect, useState } from "react";
import { CalendarClock, Plus } from "lucide-react";
import { api } from "../../api";
import { dateTime, money, parseMoney } from "../../lib/format";
import type { Customer, Loan, LoanDetail } from "../../bindings";
import { Button, Field, Input, Modal, Spinner, useToast } from "../../components/ui";

interface PaymentScheduleModalProps {
  customer: Customer | null;
  onClose: () => void;
  onUpdated: () => void;
}

export function PaymentScheduleModal({
  customer,
  onClose,
  onUpdated,
}: PaymentScheduleModalProps) {
  const notify = useToast();
  const [loans, setLoans] = useState<Loan[]>([]);
  const [loading, setLoading] = useState(true);
  const [selectedLoan, setSelectedLoan] = useState<LoanDetail | null>(null);
  const [showGrant, setShowGrant] = useState(false);
  const [newAmount, setNewAmount] = useState("");
  const [newDays, setNewDays] = useState("14");
  const [granting, setGranting] = useState(false);
  const [error, setError] = useState("");

  const loadLoans = async () => {
    if (!customer) return;
    setLoading(true);
    try {
      const list = await api.listLoans(customer.id);
      setLoans(list);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!customer) return;
    setSelectedLoan(null);
    setShowGrant(false);
    setError("");
    void loadLoans();
  }, [customer]);

  if (!customer) return null;

  const handleSelectLoan = async (loanId: string) => {
    try {
      const detail = await api.loanDetail(loanId);
      setSelectedLoan(detail);
    } catch (err) {
      notify(String(err), "error");
    }
  };

  const handleGrantLoan = async () => {
    const cents = parseMoney(newAmount);
    if (cents <= 0) {
      setError("Indica un monto mayor a cero.");
      return;
    }
    const days = Number.parseInt(newDays, 10);
    if (!Number.isInteger(days) || days < 1 || days > 365) {
      setError("El plazo debe ser de 1 a 365 días.");
      return;
    }
    const dueAt = Date.now() + days * 24 * 60 * 60 * 1000;

    setGranting(true);
    setError("");
    try {
      await api.grantLoan({
        customerId: customer.id,
        amountCents: cents,
        dueAt,
        fromCash: false,
        note: "Crédito acordado",
      });
      notify("Crédito registrado correctamente");
      setNewAmount("");
      setShowGrant(false);
      await loadLoans();
      onUpdated();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setGranting(false);
    }
  };

  return (
    <Modal
      open={Boolean(customer)}
      onClose={onClose}
      title="Calendario de pagos y créditos"
      subtitle={customer.name}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cerrar
          </Button>
          {!showGrant && (
            <Button className="flex-1" onClick={() => setShowGrant(true)}>
              <Plus size={14} /> Nuevo crédito
            </Button>
          )}
        </div>
      }
    >
      <div className="space-y-3.5">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {showGrant ? (
          <div className="space-y-3 rounded-xl border border-line bg-card p-3">
            <div className="text-xs font-semibold">Registrar nuevo crédito / préstamo</div>
            <div className="grid grid-cols-2 gap-2">
              <Field label="Monto ($)">
                <Input
                  value={newAmount}
                  onChange={(e) => setNewAmount(e.target.value)}
                  placeholder="500.00"
                  inputMode="decimal"
                  autoFocus
                />
              </Field>
              <Field label="Plazo en días">
                <Input
                  value={newDays}
                  onChange={(e) => setNewDays(e.target.value)}
                  placeholder="14"
                  inputMode="numeric"
                />
              </Field>
            </div>
            <div className="flex gap-2">
              <Button size="sm" variant="secondary" onClick={() => setShowGrant(false)}>
                Cancelar
              </Button>
              <Button size="sm" onClick={handleGrantLoan} disabled={granting}>
                {granting ? "Guardando…" : "Registrar crédito"}
              </Button>
            </div>
          </div>
        ) : null}

        {loading ? (
          <div className="py-8 text-center"><Spinner /></div>
        ) : loans.length === 0 && error ? null : loans.length === 0 ? (
          <div className="rounded-xl border border-line p-6 text-center text-xs text-muted">
            Este cliente no tiene créditos ni préstamos registrados.
          </div>
        ) : (
          <div className="space-y-2">
            {loans.map((loan) => {
              const isSelected = selectedLoan?.id === loan.id;
              const isOverdue = loan.status === "vencido";
              const isPaid = loan.status === "liquidado";
              return (
                <div
                  key={loan.id}
                  role="button"
                  tabIndex={0}
                  aria-expanded={isSelected}
                  onClick={() => handleSelectLoan(loan.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      void handleSelectLoan(loan.id);
                    }
                  }}
                  className={`cursor-pointer rounded-xl border p-3 transition-colors ${
                    isSelected
                      ? "border-lime/40 bg-lime/10"
                      : isOverdue
                        ? "border-danger/40 bg-danger/5"
                        : "border-control-line bg-surface hover:border-line/80"
                  }`}
                >
                  <div className="flex items-start justify-between">
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="text-sm font-semibold">{money(loan.amount_cents)}</span>
                        <span className={`rounded-md px-1.5 py-0.5 text-xs font-bold uppercase ${
                          isPaid ? "bg-card text-muted" : isOverdue ? "bg-danger/20 text-danger" : "bg-good-soft text-good"
                        }`}>
                          {loan.status}
                        </span>
                      </div>
                      <div className="mt-1 flex items-center gap-1.5 text-xs text-muted">
                        <CalendarClock size={12} />
                        {loan.due_at ? `Vence: ${new Date(loan.due_at).toLocaleDateString("es-MX")}` : "Sin fecha límite"}
                      </div>
                    </div>
                    <div className="text-right">
                      <div className="text-xs uppercase text-muted">Resta</div>
                      <div className="text-sm font-bold tabular-nums text-paper">
                        {money(loan.balance_cents)}
                      </div>
                    </div>
                  </div>

                  {/* Detalle desplegado de abonos */}
                  {isSelected && selectedLoan && (
                    <div className="mt-3 border-t border-line/60 pt-2 text-xs">
                      <div className="font-semibold text-muted">Historial de abonos ({selectedLoan.payments.length})</div>
                      {selectedLoan.payments.length === 0 ? (
                        <div className="py-1 text-muted">Aún no hay abonos a este crédito.</div>
                      ) : (
                        <div className="mt-1.5 space-y-1">
                          {selectedLoan.payments.map((p, idx) => (
                            <div key={idx} className="flex justify-between rounded-md bg-ink px-2 py-1 tabular-nums">
                              <span className="text-muted">{dateTime(p.created_at)}</span>
                              <span className="font-semibold text-good">+{money(p.amount_cents)}</span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </Modal>
  );
}
