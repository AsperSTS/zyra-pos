import { useMemo, useState } from "react";
import { HandCoins, History, Pencil, Phone, Plus, Search, UserRound } from "lucide-react";
import { dateTime, includesFolded, money } from "../../lib/format";
import type { Customer } from "../../bindings";
import { CustomerModal } from "./CustomerModal";
import { PaymentModal } from "./PaymentModal";
import { PaymentScheduleModal } from "./PaymentScheduleModal";
import { Badge, Button, Card, Empty, Input, cn } from "../../components/ui";
import { PhoneAction, StatRow } from "../../components/phone";
import { usePhone } from "../../lib/usePhone";

type CustomerFilter = "todos" | "deuda" | "favor";

export function CustomersScreen({
  customers,
  reload,
}: {
  customers: Customer[];
  reload: () => Promise<void>;
}) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<CustomerFilter>("todos");
  const [modalCustomer, setModalCustomer] = useState<Customer | null | undefined>(undefined);
  const [payCustomer, setPayCustomer] = useState<Customer | null>(null);
  const [scheduleCustomer, setScheduleCustomer] = useState<Customer | null>(null);
  const phone = usePhone();

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return customers.filter((c) => {
      if (filter === "deuda" && c.balance_cents <= 0) return false;
      if (filter === "favor" && c.balance_cents >= 0) return false;
      if (!needle) return true;
      return (
        includesFolded(c.name, needle) ||
        c.phone.includes(needle) ||
        includesFolded(c.tax_id, needle)
      );
    });
  }, [customers, query, filter]);

  const stats = useMemo(() => {
    let owed = 0;
    let inFavor = 0;
    let debtors = 0;
    let favored = 0;
    for (const c of customers) {
      if (c.balance_cents > 0) {
        owed += c.balance_cents;
        debtors += 1;
      } else if (c.balance_cents < 0) {
        inFavor += Math.abs(c.balance_cents);
        favored += 1;
      }
    }
    return { owed, inFavor, debtors, favored };
  }, [customers]);

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-3 pt-3 md:px-6 md:pb-4 md:pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Clientes y créditos</h1>
            <p className="hidden text-xs text-muted md:block">Fiados, calendario de abonos y saldo a favor visible.</p>
          </div>
          {!phone && (
            <Button onClick={() => setModalCustomer(null)}>
              <Plus size={16} /> Nuevo cliente
            </Button>
          )}
        </div>

        <div className="mt-3 md:mt-4">
          <StatRow
            className="grid-cols-2 lg:grid-cols-3"
            stats={[
              { label: "Total por cobrar", value: money(stats.owed), tone: stats.owed > 0 ? "warn" : undefined, hint: `${stats.debtors} con deuda` },
              { label: "Saldo a favor clientes", value: money(stats.inFavor), tone: stats.inFavor > 0 ? "lime" : undefined, hint: `${stats.favored} con saldo a favor` },
              { label: "Total clientes", value: customers.length },
            ]}
          />
        </div>

        <div className="mt-3 flex flex-col md:mt-4 gap-2 sm:flex-row sm:items-center">
          <div className="relative flex-1">
            <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
            <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Buscar por nombre, teléfono o RFC…" className="pl-9" />
          </div>
          <div className="flex gap-1.5">
            {(["todos", "deuda", "favor"] as CustomerFilter[]).map((f) => (
              <button
                key={f}
                onClick={() => setFilter(f)}
                className={cn(
                  "rounded-lg border px-2.5 py-2 text-[12px] font-semibold transition-colors",
                  filter === f ? "border-lime/40 bg-lime/10 text-lime" : "border-line bg-card text-muted hover:text-paper"
                )}
              >
                {f === "todos" ? "Todos" : f === "deuda" ? `Con deuda (${stats.debtors})` : `Saldo a favor (${stats.favored})`}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 pb-24 pt-3 md:px-6 md:py-4">
        {filtered.length === 0 ? (
          <Empty
            icon={<UserRound size={20} />}
            title="Sin clientes"
            hint={query ? "Ningún cliente coincide con la búsqueda." : "Registra tu primer cliente para vender fiado y registrar abonos."}
            action={!query && !phone ? <Button onClick={() => setModalCustomer(null)}><Plus size={16} /> Nuevo cliente</Button> : undefined}
          />
        ) : (
          <div className="space-y-2">
            {filtered.map((c) => {
              const owes = c.balance_cents > 0;
              const hasFavor = c.balance_cents < 0;
              return (
                <Card key={c.id} className="p-3.5">
                  <div className="flex items-start gap-3">
                    <div className="grid h-10 w-10 shrink-0 place-items-center rounded-full border border-line bg-ink text-muted">
                      <UserRound size={16} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-sm font-semibold">{c.name}</span>
                        {owes && <Badge tone="warn">Debe {money(c.balance_cents)}</Badge>}
                        {hasFavor && <Badge tone="lime">Saldo a favor {money(Math.abs(c.balance_cents))}</Badge>}
                        {c.tax_id && <Badge>RFC: {c.tax_id}</Badge>}
                      </div>
                      <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted">
                        {c.phone && <span className="inline-flex items-center gap-1"><Phone size={11} /> {c.phone}</span>}
                        {c.last_sale && <span>Última compra {dateTime(c.last_sale)}</span>}
                        {c.note && <span className="truncate italic">{c.note}</span>}
                      </div>
                    </div>
                    <div className="text-right">
                      <div className="text-[10px] uppercase tracking-wider text-muted">Estado</div>
                      <div className={cn("text-base font-bold tabular-nums", owes ? "text-warn" : hasFavor ? "text-lime" : "text-muted")}>
                        {owes ? money(c.balance_cents) : hasFavor ? `+${money(Math.abs(c.balance_cents))}` : "$0.00"}
                      </div>
                    </div>
                  </div>

                  <div className="mt-3 flex flex-wrap items-center justify-end gap-1.5 border-t border-line/50 pt-2">
                    <Button variant="ghost" size="sm" onClick={() => setPayCustomer(c)}>
                      <HandCoins size={14} /> Abonar
                    </Button>
                    <Button variant="ghost" size="sm" onClick={() => setScheduleCustomer(c)}>
                      <History size={14} /> Calendario / Créditos
                    </Button>
                    <Button variant="ghost" size="sm" onClick={() => setModalCustomer(c)}>
                      <Pencil size={14} /> Editar
                    </Button>
                  </div>
                </Card>
              );
            })}
          </div>
        )}
      </div>

      <PhoneAction onClick={() => setModalCustomer(null)} icon={<Plus size={20} />}>Nuevo cliente</PhoneAction>
      {modalCustomer !== undefined && (
        <CustomerModal open onClose={() => setModalCustomer(undefined)} customer={modalCustomer} onSaved={() => void reload()} />
      )}
      {payCustomer && (
        <PaymentModal customer={payCustomer} onClose={() => setPayCustomer(null)} onSaved={() => void reload()} />
      )}
      {scheduleCustomer && (
        <PaymentScheduleModal customer={scheduleCustomer} onClose={() => setScheduleCustomer(null)} onUpdated={() => void reload()} />
      )}
    </div>
  );
}
