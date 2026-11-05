import { useMemo, useState } from "react";
import {
  HandCoins,
  Pencil,
  Phone,
  Plus,
  Search,
  UserRound,
  Wallet,
} from "lucide-react";
import { api } from "../api";
import { dateTime, money, parseMoney } from "../lib/format";
import type { Customer } from "../bindings";
import { CustomerForm } from "../components/CustomerForm";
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

export function Customers({
  customers,
  reload,
}: {
  customers: Customer[];
  reload: () => Promise<void>;
}) {
  const [query, setQuery] = useState("");
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<Customer | null>(null);
  const [payFor, setPayFor] = useState<Customer | null>(null);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return customers;
    return customers.filter(
      (customer) =>
        customer.name.toLowerCase().includes(needle) ||
        customer.phone.includes(needle),
    );
  }, [customers, query]);

  const totalOwed = useMemo(
    () =>
      customers.reduce(
        (sum, customer) => sum + Math.max(0, customer.balance_cents),
        0,
      ),
    [customers],
  );
  const debtors = customers.filter((c) => c.balance_cents > 0).length;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Clientes</h1>
            <p className="text-xs text-muted">
              Fiados y abonos. Todo se registra en el mismo log.
            </p>
          </div>
          <Button
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            <Plus size={16} /> Nuevo cliente
          </Button>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-2.5">
          <Stat label="Por cobrar" value={money(totalOwed)} tone="warn" />
          <Stat
            label="Clientes con saldo"
            value={debtors}
            hint={`${customers.length} en total`}
          />
        </div>

        <div className="relative mt-4">
          <Search
            size={16}
            className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted"
          />
          <Input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Buscar por nombre o teléfono…"
            className="pl-9"
          />
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {filtered.length === 0 ? (
          <Empty
            icon={<UserRound size={20} />}
            title="Sin clientes"
            hint="Agrega clientes para vender fiado y llevar abonos."
            action={
              !query ? (
                <Button
                  onClick={() => {
                    setEditing(null);
                    setFormOpen(true);
                  }}
                >
                  <Plus size={16} /> Nuevo cliente
                </Button>
              ) : undefined
            }
          />
        ) : (
          <div className="space-y-2">
            {filtered.map((customer) => (
              <Card key={customer.id} className="px-3 py-3">
                <div className="flex items-start gap-3">
                  <div className="grid h-10 w-10 shrink-0 place-items-center rounded-full border border-line bg-ink text-muted">
                    <UserRound size={16} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-sm font-semibold">
                        {customer.name}
                      </span>
                      {customer.balance_cents > 0 && (
                        <Badge tone="warn">debe</Badge>
                      )}
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted">
                      {customer.phone && (
                        <span className="inline-flex items-center gap-1">
                          <Phone size={11} /> {customer.phone}
                        </span>
                      )}
                      {customer.last_sale && (
                        <span>última compra {dateTime(customer.last_sale)}</span>
                      )}
                    </div>
                    {customer.note && (
                      <div className="mt-1 text-[11px] text-muted/80">
                        {customer.note}
                      </div>
                    )}
                  </div>
                  <div className="text-right">
                    <div className="text-[10px] uppercase tracking-wider text-muted">
                      Saldo
                    </div>
                    <div
                      className={
                        customer.balance_cents > 0
                          ? "text-base font-semibold tabular-nums text-warn"
                          : "text-base font-semibold tabular-nums text-muted"
                      }
                    >
                      {money(customer.balance_cents)}
                    </div>
                  </div>
                </div>

                <div className="mt-2.5 flex items-center justify-end gap-1.5">
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={customer.balance_cents <= 0}
                    onClick={() => setPayFor(customer)}
                  >
                    <HandCoins size={14} /> Abonar
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                      setEditing(customer);
                      setFormOpen(true);
                    }}
                  >
                    <Pencil size={14} /> Editar
                  </Button>
                </div>
              </Card>
            ))}
          </div>
        )}
      </div>

      <CustomerForm
        open={formOpen}
        onClose={() => setFormOpen(false)}
        customer={editing}
        onSaved={() => void reload()}
      />

      <PaymentForm
        customer={payFor}
        onClose={() => setPayFor(null)}
        onSaved={() => {
          void reload();
          setPayFor(null);
        }}
      />
    </div>
  );
}

function PaymentForm({
  customer,
  onClose,
  onSaved,
}: {
  customer: Customer | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const notify = useToast();
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState("efectivo");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  if (!customer) return null;
  const owed = Math.max(0, customer.balance_cents);

  const submit = async () => {
    const cents = parseMoney(amount);
    if (cents <= 0) {
      setError("Escribe un monto mayor que cero.");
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
      notify(`Abono de ${money(cents)} registrado`);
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
      open
      onClose={onClose}
      title="Registrar abono"
      subtitle={customer.name}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Guardando…" : "Abonar"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <div className="flex items-center justify-between rounded-xl border border-warn/20 bg-warn/5 px-3.5 py-3">
          <span className="inline-flex items-center gap-2 text-xs text-warn">
            <Wallet size={14} /> Saldo actual
          </span>
          <span className="text-lg font-semibold tabular-nums text-warn">
            {money(owed)}
          </span>
        </div>

        <Field label="Monto del abono">
          <Input
            value={amount}
            onChange={(event) => setAmount(event.target.value)}
            placeholder={(owed / 100).toFixed(2)}
            inputMode="decimal"
            className="h-12 text-xl font-semibold"
            autoFocus
          />
        </Field>

        <div className="grid grid-cols-2 gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => setAmount((owed / 100).toFixed(2))}
          >
            Liquidar {money(owed)}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => setAmount(((owed / 2) / 100).toFixed(2))}
          >
            Mitad {money(Math.round(owed / 2))}
          </Button>
        </div>

        <Field label="Forma">
          <Select value={method} onChange={(event) => setMethod(event.target.value)}>
            <option value="efectivo">Efectivo</option>
            <option value="transferencia">Transferencia</option>
            <option value="tarjeta">Tarjeta</option>
          </Select>
        </Field>

        <Field label="Nota">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Pago parcial, semana…"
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
