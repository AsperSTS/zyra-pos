import { useCallback, useEffect, useMemo, useState } from "react";
import {
  BarChart3,
  ChevronRight,
  ReceiptText,
  TrendingDown,
  TrendingUp,
} from "lucide-react";
import { api } from "../api";
import {
  dateTime,
  dayEnd,
  dayStart,
  daysAgo,
  money,
  monthStart,
  paymentLabel,
} from "../lib/format";
import type { Customer, Report, SaleDetail, SaleSummary } from "../bindings";
import { Receipt } from "../components/Receipt";
import {
  Badge,
  Button,
  Card,
  Empty,
  Modal,
  Spinner,
  Stat,
  cn,
  useToast,
} from "../components/ui";

type Range = "hoy" | "semana" | "mes" | "todo";

const RANGES: { id: Range; label: string }[] = [
  { id: "hoy", label: "Hoy" },
  { id: "semana", label: "7 días" },
  { id: "mes", label: "Este mes" },
  { id: "todo", label: "Todo" },
];

function bounds(range: Range): [number, number] {
  if (range === "hoy") return [dayStart(), dayEnd()];
  if (range === "semana") return [daysAgo(6), dayEnd()];
  if (range === "mes") return [monthStart(), dayEnd()];
  return [0, Date.now() + 86_400_000];
}

export function Reports({
  customers,
  reload,
}: {
  customers: Customer[];
  reload: () => Promise<void>;
}) {
  const notify = useToast();
  const [range, setRange] = useState<Range>("hoy");
  const [report, setReport] = useState<Report | null>(null);
  const [sales, setSales] = useState<SaleSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [detail, setDetail] = useState<SaleDetail | null>(null);
  const [cancelFor, setCancelFor] = useState<SaleSummary | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    const [from, to] = bounds(range);
    try {
      const [nextReport, nextSales] = await Promise.all([
        api.report(from, to),
        api.listSales(from, to, 200),
      ]);
      setReport(nextReport);
      setSales(nextSales);
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setLoading(false);
    }
  }, [range, notify]);

  useEffect(() => {
    void load();
  }, [load]);

  const openDetail = async (sale: SaleSummary) => {
    const full = await api.getSale(sale.id);
    if (full) setDetail(full);
  };

  const maxDay = useMemo(
    () => Math.max(1, ...(report?.by_day.map((d) => d.total_cents) ?? [1])),
    [report],
  );

  const maxTop = useMemo(
    () => Math.max(1, ...(report?.top_products.map((p) => p.total_cents) ?? [1])),
    [report],
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Reportes</h1>
            <p className="text-xs text-muted">
              Ventas, utilidad y gastos del periodo.
            </p>
          </div>
          <div className="flex gap-1.5">
            {RANGES.map((item) => (
              <button
                key={item.id}
                onClick={() => setRange(item.id)}
                className={cn(
                  "rounded-lg border px-2.5 py-2 text-[12px] font-semibold transition-colors",
                  range === item.id
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-line bg-card text-muted hover:text-paper",
                )}
              >
                {item.label}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {loading && !report ? (
          <div className="flex items-center justify-center py-20 text-muted">
            <Spinner /> <span className="ml-2 text-sm">Calculando…</span>
          </div>
        ) : !report ? null : (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
              <Stat
                label="Vendido"
                value={money(report.total_cents)}
                hint={`${report.tickets} tickets`}
                tone="lime"
              />
              <Stat
                label="Ticket promedio"
                value={money(report.average_ticket_cents)}
              />
              <Stat
                label="Utilidad bruta"
                value={money(report.profit_cents)}
                hint={
                  report.discount_cents > 0
                    ? `desc. ${money(report.discount_cents)}`
                    : undefined
                }
              />
              <Stat
                label="Neto"
                value={money(report.net_cents)}
                hint={`gastos ${money(report.expenses_cents)}`}
                tone={report.net_cents < 0 ? "danger" : undefined}
              />
            </div>

            <div className="grid gap-4 lg:grid-cols-2">
              <Card className="px-4 py-4">
                <div className="mb-3 flex items-center gap-2 text-sm font-semibold">
                  <TrendingUp size={16} className="text-lime" /> Por día
                </div>
                {report.by_day.length === 0 ? (
                  <div className="py-6 text-center text-xs text-muted">
                    Sin ventas en el periodo.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {report.by_day.map((day) => (
                      <div key={day.day} className="flex items-center gap-2">
                        <span className="w-16 shrink-0 text-[11px] text-muted">
                          {day.day.slice(5)}
                        </span>
                        <div className="h-2 flex-1 overflow-hidden rounded-full bg-ink">
                          <div
                            className="h-full rounded-full bg-lime/70"
                            style={{
                              width: `${Math.max(2, (day.total_cents / maxDay) * 100)}%`,
                            }}
                          />
                        </div>
                        <span className="w-20 shrink-0 text-right text-[11px] tabular-nums">
                          {money(day.total_cents)}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </Card>

              <Card className="px-4 py-4">
                <div className="mb-3 flex items-center gap-2 text-sm font-semibold">
                  <BarChart3 size={16} className="text-info" /> Formas de pago
                </div>
                {report.by_method.length === 0 ? (
                  <div className="py-6 text-center text-xs text-muted">
                    Sin cobros en el periodo.
                  </div>
                ) : (
                  <div className="space-y-2.5">
                    {report.by_method.map((method) => (
                      <div
                        key={method.method}
                        className="flex items-center justify-between gap-2"
                      >
                        <span className="text-[13px]">
                          {paymentLabel(method.method)}
                        </span>
                        <div className="flex items-center gap-2">
                          <Badge>{method.count}</Badge>
                          <span className="w-24 text-right text-[13px] font-semibold tabular-nums">
                            {money(method.total_cents)}
                          </span>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </Card>
            </div>

            <Card className="overflow-hidden">
              <div className="border-b border-line px-4 py-3 text-sm font-semibold">
                Más vendidos
              </div>
              {report.top_products.length === 0 ? (
                <div className="px-4 py-8 text-center text-xs text-muted">
                  Sin productos vendidos.
                </div>
              ) : (
                <div className="divide-y divide-line">
                  {report.top_products.map((product, index) => (
                    <div
                      key={`${product.product_id || product.name}-${index}`}
                      className="flex items-center gap-3 px-4 py-2.5"
                    >
                      <span className="w-4 text-[11px] font-semibold text-muted">
                        {index + 1}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[13px] font-medium">
                          {product.name}
                        </div>
                        <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-ink">
                          <div
                            className="h-full rounded-full bg-info/60"
                            style={{
                              width: `${Math.max(3, (product.total_cents / maxTop) * 100)}%`,
                            }}
                          />
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-[13px] font-semibold tabular-nums">
                          {money(product.total_cents)}
                        </div>
                        <div className="text-[10px] text-muted">
                          {(product.qty_milli / 1000).toLocaleString("es-MX")} u.
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </Card>

            <Card className="overflow-hidden">
              <div className="flex items-center justify-between border-b border-line px-4 py-3">
                <div className="text-sm font-semibold">Tickets</div>
                <Badge>{sales.length}</Badge>
              </div>
              {sales.length === 0 ? (
                <Empty
                  icon={<ReceiptText size={20} />}
                  title="Sin ventas"
                  hint="Las ventas cobradas aparecen aquí al instante."
                />
              ) : (
                <div className="divide-y divide-line">
                  {sales.map((sale) => (
                    <button
                      key={sale.id}
                      onClick={() => void openDetail(sale)}
                      className="flex w-full items-center gap-3 px-4 py-3 text-left transition-colors hover:bg-line-soft"
                    >
                      <div className="grid h-9 w-9 shrink-0 place-items-center rounded-lg border border-line bg-ink text-muted">
                        <ReceiptText size={15} />
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-[12px] font-semibold">
                            {sale.folio}
                          </span>
                          {sale.status === "cancelada" ? (
                            <Badge tone="danger">cancelada</Badge>
                          ) : (
                            <Badge>{paymentLabel(sale.payment_method)}</Badge>
                          )}
                        </div>
                        <div className="truncate text-[11px] text-muted">
                          {dateTime(sale.created_at)} ·{" "}
                          {sale.summary || "sin artículos"}
                        </div>
                      </div>
                      <div
                        className={cn(
                          "text-sm font-semibold tabular-nums",
                          sale.status === "cancelada" && "line-through opacity-50",
                        )}
                      >
                        {money(sale.total_cents)}
                      </div>
                      <ChevronRight size={16} className="text-muted" />
                    </button>
                  ))}
                </div>
              )}
            </Card>
          </div>
        )}
      </div>

      <Receipt
        open={Boolean(detail)}
        sale={detail}
        customers={customers}
        onClose={() => setDetail(null)}
        onNewSale={() => setDetail(null)}
        onCancel={
          detail && detail.status !== "cancelada"
            ? () => {
                const sale = sales.find((item) => item.id === detail.id);
                if (sale) {
                  setDetail(null);
                  setCancelFor(sale);
                }
              }
            : undefined
        }
      />

      <CancelDialog
        sale={cancelFor}
        onClose={() => setCancelFor(null)}
        onDone={async () => {
          setCancelFor(null);
          await reload();
          await load();
        }}
      />
    </div>
  );
}

function CancelDialog({
  sale,
  onClose,
  onDone,
}: {
  sale: SaleSummary | null;
  onClose: () => void;
  onDone: () => Promise<void>;
}) {
  const notify = useToast();
  const [reason, setReason] = useState("error de captura");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  if (!sale) return null;

  const submit = async () => {
    setSaving(true);
    setError("");
    try {
      await api.cancelSale(sale.id, reason.trim() || "sin motivo");
      notify(`Ticket ${sale.folio} cancelado; stock devuelto`);
      await onDone();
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
      title="Cancelar ticket"
      subtitle={`${sale.folio} · ${money(sale.total_cents)}`}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Mejor no
          </Button>
          <Button variant="danger" className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Cancelando…" : "Cancelar venta"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <div className="flex items-center gap-2 rounded-xl border border-warn/20 bg-warn/5 px-3 py-2.5 text-xs text-warn">
          <TrendingDown size={14} />
          La mercancía vuelve al inventario como movimiento, no se borra nada.
        </div>
        <label className="block">
          <span className="mb-1.5 block text-[11px] font-semibold uppercase tracking-wider text-muted">
            Motivo
          </span>
          <input
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            className="h-11 w-full rounded-xl border border-line bg-ink px-3.5 text-sm text-paper outline-none focus:border-lime/60"
          />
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
