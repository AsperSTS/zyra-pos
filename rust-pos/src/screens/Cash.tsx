import { useState } from "react";
import {
  ArrowDownLeft,
  ArrowUpRight,
  Banknote,
  LockKeyhole,
  ReceiptText,
  UnlockKeyhole,
  Wallet,
} from "lucide-react";
import { api } from "../api";
import { dateTime, money, parseMoney } from "../lib/format";
import type { Customer, CashStatus } from "../bindings";
import { Loans } from "./Loans";
import {
  Badge,
  Button,
  Card,
  Empty,
  Field,
  Input,
  Modal,
  Select,
  Stat,
  useToast,
} from "../components/ui";

export function Cash({
  cash,
  customers,
  reload,
}: {
  cash: CashStatus;
  customers: Customer[];
  reload: () => Promise<void>;
}) {
  const [openDialog, setOpenDialog] = useState(false);
  const [closeDialog, setCloseDialog] = useState(false);
  const [moveDialog, setMoveDialog] = useState<"in" | "out" | null>(null);
  const [expenseDialog, setExpenseDialog] = useState(false);
  const [section, setSection] = useState<"caja" | "prestamos">("caja");

  const switcher = (
    <div className="flex gap-1 border-b border-line bg-surface px-4 py-2 md:px-6">
      {(
        [
          ["caja", "Caja"],
          ["prestamos", "Préstamos"],
        ] as const
      ).map(([id, label]) => (
        <button
          key={id}
          onClick={() => setSection(id)}
          className={
            section === id
              ? "rounded-full bg-hot-lime px-4 py-1.5 text-[12px] font-extrabold text-ink"
              : "rounded-full px-4 py-1.5 text-[12px] font-bold text-muted hover:text-paper"
          }
        >
          {label}
        </button>
      ))}
    </div>
  );

  if (section === "prestamos") {
    return (
      <div className="flex h-full min-h-0 flex-col">
        {switcher}
        <Loans customers={customers} reload={reload} />
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Caja</h1>
            <p className="text-xs text-muted">
              Turno de este dispositivo. No interfiere con otras cajas.
            </p>
          </div>
          {cash.open ? (
            <Badge tone="lime">
              <UnlockKeyhole size={10} /> Abierta
            </Badge>
          ) : (
            <Badge>
              <LockKeyhole size={10} /> Cerrada
            </Badge>
          )}
        </div>
      </div>

      {switcher}
      <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {cash.open ? (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
              <Stat
                label="Esperado en caja"
                value={money(cash.expected_cents)}
                tone="lime"
                hint={`abrió ${dateTime(cash.session.opened_at)}`}
              />
              <Stat
                label="Fondo inicial"
                value={money(cash.session.opening_cents)}
              />
              <Stat
                label="Ventas efectivo"
                value={money(cash.cash_sales_cents)}
                hint={`${cash.sales_count} tickets`}
              />
              <Stat
                label="Entradas / salidas"
                value={`${money(cash.moves_in_cents)} / ${money(cash.moves_out_cents)}`}
              />
            </div>

            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              <Button variant="secondary" onClick={() => setMoveDialog("in")}>
                <ArrowDownLeft size={16} /> Entrada
              </Button>
              <Button variant="secondary" onClick={() => setMoveDialog("out")}>
                <ArrowUpRight size={16} /> Salida
              </Button>
              <Button variant="secondary" onClick={() => setExpenseDialog(true)}>
                <ReceiptText size={16} /> Gasto
              </Button>
              <Button onClick={() => setCloseDialog(true)}>
                <LockKeyhole size={16} /> Cerrar caja
              </Button>
            </div>

            <Card className="overflow-hidden">
              <div className="border-b border-line px-4 py-3">
                <div className="text-sm font-semibold">
                  Movimientos del turno
                </div>
                <div className="text-[11px] text-muted">
                  Cada movimiento queda en el log y se sincroniza.
                </div>
              </div>
              {cash.moves.length === 0 ? (
                <Empty
                  icon={<Wallet size={20} />}
                  title="Sin movimientos"
                  hint="Las ventas en efectivo no aparecen aquí: ya están contadas en el esperado."
                />
              ) : (
                <div className="divide-y divide-line">
                  {cash.moves.map((move) => (
                    <div
                      key={move.id}
                      className="flex items-center justify-between gap-3 px-4 py-3"
                    >
                      <div className="flex items-center gap-2.5">
                        <span
                          className={
                            move.kind === "in"
                              ? "grid h-8 w-8 place-items-center rounded-lg bg-lime/10 text-lime"
                              : "grid h-8 w-8 place-items-center rounded-lg bg-danger/10 text-danger"
                          }
                        >
                          {move.kind === "in" ? (
                            <ArrowDownLeft size={14} />
                          ) : (
                            <ArrowUpRight size={14} />
                          )}
                        </span>
                        <div>
                          <div className="text-[13px] font-semibold">
                            {move.reason || (move.kind === "in" ? "Entrada" : "Salida")}
                          </div>
                          <div className="text-[11px] text-muted">
                            {dateTime(move.created_at)}
                          </div>
                        </div>
                      </div>
                      <span
                        className={
                          move.kind === "in"
                            ? "text-sm font-semibold tabular-nums text-lime"
                            : "text-sm font-semibold tabular-nums text-danger"
                        }
                      >
                        {move.kind === "in" ? "+" : "−"}
                        {money(move.amount_cents)}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </Card>
          </div>
        ) : (
          <div className="space-y-4">
            <Card className="px-5 py-8 text-center">
              <div className="mx-auto grid h-14 w-14 place-items-center rounded-2xl border border-line bg-ink text-muted">
                <Banknote size={24} />
              </div>
              <div className="mt-3 text-base font-semibold">Caja cerrada</div>
              <p className="mx-auto mt-1 max-w-sm text-xs text-muted">
                Abre caja para llevar el fondo del día y cuadrar el efectivo al
                final del turno. Puedes vender sin abrir caja; solo no habrá
                corte.
              </p>
              <Button className="mt-4" onClick={() => setOpenDialog(true)}>
                <UnlockKeyhole size={16} /> Abrir caja
              </Button>
            </Card>

            {cash.last && (
              <Card className="px-4 py-3.5">
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                  Último corte
                </div>
                <div className="mt-2 grid grid-cols-2 gap-3 text-sm sm:grid-cols-4">
                  <div>
                    <div className="text-[10px] uppercase text-muted">Abrió</div>
                    <div>{dateTime(cash.last.opened_at)}</div>
                  </div>
                  <div>
                    <div className="text-[10px] uppercase text-muted">Cerró</div>
                    <div>
                      {cash.last.closed_at ? dateTime(cash.last.closed_at) : "—"}
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] uppercase text-muted">Esperado</div>
                    <div>{money(cash.last.expected_cents ?? 0)}</div>
                  </div>
                  <div>
                    <div className="text-[10px] uppercase text-muted">Diferencia</div>
                    <div
                      className={
                        (cash.last.difference_cents ?? 0) === 0
                          ? "text-lime"
                          : "text-warn"
                      }
                    >
                      {money(cash.last.difference_cents ?? 0)}
                    </div>
                  </div>
                </div>
              </Card>
            )}
          </div>
        )}
      </div>

      <OpenDialog
        open={openDialog}
        onClose={() => setOpenDialog(false)}
        onSaved={() => {
          void reload();
          setOpenDialog(false);
        }}
      />
      {cash.open && (
        <CloseDialog
          open={closeDialog}
          expected={cash.expected_cents}
          onClose={() => setCloseDialog(false)}
          onSaved={() => {
            void reload();
            setCloseDialog(false);
          }}
        />
      )}
      <MoveDialog
        kind={moveDialog}
        onClose={() => setMoveDialog(null)}
        onSaved={() => {
          void reload();
          setMoveDialog(null);
        }}
      />
      <ExpenseDialog
        open={expenseDialog}
        onClose={() => setExpenseDialog(false)}
        onSaved={() => {
          void reload();
          setExpenseDialog(false);
        }}
      />
    </div>
  );
}

function OpenDialog({
  open,
  onClose,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [amount, setAmount] = useState("500.00");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const submit = async () => {
    setSaving(true);
    setError("");
    try {
      await api.openCash({ openingCents: parseMoney(amount), note: note.trim() });
      onSaved();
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
      title="Abrir caja"
      subtitle="Fondo inicial en efectivo"
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Abriendo…" : "Abrir caja"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Fondo inicial">
          <Input
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            inputMode="decimal"
            className="h-12 text-xl font-semibold"
            autoFocus
          />
        </Field>
        <Field label="Nota">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Turno de la mañana"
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

function CloseDialog({
  open,
  expected,
  onClose,
  onSaved,
}: {
  open: boolean;
  expected: number;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [counted, setCounted] = useState((expected / 100).toFixed(2));
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const countedCents = parseMoney(counted);
  const difference = countedCents - expected;

  const submit = async () => {
    setSaving(true);
    setError("");
    try {
      await api.closeCash({ countedCents, note: note.trim() });
      onSaved();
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
      title="Cerrar caja"
      subtitle={`Esperado ${money(expected)}`}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Cerrando…" : "Cerrar turno"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Efectivo contado">
          <Input
            value={counted}
            onChange={(event) => setCounted(event.target.value)}
            inputMode="decimal"
            className="h-12 text-xl font-semibold"
            autoFocus
          />
        </Field>
        <div className="grid grid-cols-3 gap-2 rounded-xl border border-line bg-ink p-3 text-center">
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Esperado
            </div>
            <div className="text-sm font-semibold">{money(expected)}</div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Contado
            </div>
            <div className="text-sm font-semibold">{money(countedCents)}</div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Diferencia
            </div>
            <div
              className={
                difference === 0
                  ? "text-sm font-semibold text-lime"
                  : "text-sm font-semibold text-warn"
              }
            >
              {money(difference)}
            </div>
          </div>
        </div>
        <Field label="Nota del corte">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Faltó cambio, propina…"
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

function MoveDialog({
  kind,
  onClose,
  onSaved,
}: {
  kind: "in" | "out" | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [amount, setAmount] = useState("");
  const [reason, setReason] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  if (!kind) return null;

  const submit = async () => {
    const cents = parseMoney(amount);
    if (cents <= 0) {
      setError("El monto debe ser mayor que cero.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.addCashMove({
        kind,
        amountCents: cents,
        reason: reason.trim() || (kind === "in" ? "Entrada" : "Salida"),
      });
      setAmount("");
      setReason("");
      onSaved();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={kind === "in" ? "Entrada de efectivo" : "Salida de efectivo"}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Guardando…" : "Registrar"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Monto">
          <Input
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            inputMode="decimal"
            className="h-12 text-xl font-semibold"
            autoFocus
          />
        </Field>
        <Field label="Motivo">
          <Input
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            placeholder={kind === "in" ? "Cambio, aporte…" : "Proveedor, retiro…"}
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

function ExpenseDialog({
  open,
  onClose,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const notify = useToast();
  const [amount, setAmount] = useState("");
  const [category, setCategory] = useState("insumos");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const submit = async () => {
    const cents = parseMoney(amount);
    if (cents <= 0) {
      setError("El gasto debe ser mayor que cero.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.addExpense({ category, amountCents: cents, note: note.trim() });
      notify("Gasto registrado");
      setAmount("");
      setNote("");
      onSaved();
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
      title="Registrar gasto"
      subtitle="No mueve el efectivo de la caja; se resta en reportes."
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Guardando…" : "Registrar gasto"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Monto">
          <Input
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            inputMode="decimal"
            className="h-12 text-xl font-semibold"
            autoFocus
          />
        </Field>
        <Field label="Categoría">
          <Select
            value={category}
            onChange={(event) => setCategory(event.target.value)}
          >
            <option value="insumos">Insumos</option>
            <option value="renta">Renta</option>
            <option value="servicios">Servicios</option>
            <option value="transporte">Transporte</option>
            <option value="otro">Otro</option>
          </Select>
        </Field>
        <Field label="Nota">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Proveedor, ticket…"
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
