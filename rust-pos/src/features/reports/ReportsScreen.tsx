import { useEffect, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { RowSkeletons, StatSkeletons } from "../../components/Skeleton";
import { BarChart3, ReceiptText, TrendingUp } from "lucide-react";
import { api } from "../../api";
import { countLabel, dateTime, dayEnd, dayStart, daysAgo, money, monthStart, paymentLabel, periodBounds } from "../../lib/format";
import { PeriodPicker } from "../../components/PeriodPicker";
import type { Customer, Report, SaleDetail, SaleSummary } from "../../bindings";
import { Receipt } from "../receipt";
import { SalesChartSvg } from "./SalesChartSvg";
import { PaymentMethodsChart } from "./PaymentMethodsChart";
import { TopProductsList } from "./TopProductsList";
import { Badge, Button, Card, Empty, cn, useToast } from "../../components/ui";
import { ScreenHeader } from "../../components/ScreenHeader";
import { StatRow } from "../../components/phone";
import { usePhone } from "../../lib/usePhone";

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

export function ReportsScreen({
  customers,
  reload,
  ticket,
}: {
  customers: Customer[];
  reload: () => Promise<void>;
  ticket?: { businessName: string; footer: string };
}) {
  const notify = useToast();
  const [range, setRange] = useState<Range>("hoy");
  // Mes o año concreto elegido en la lista; vacío = se usan los botones de rango.
  const [picked, setPicked] = useState("");
  const [detail, setDetail] = useState<SaleDetail | null>(null);
  // Último mes con ventas, para ofrecerlo cuando el periodo elegido no tiene ninguna.
  const monthsQuery = useQuery({ queryKey: ["sales-months"], queryFn: () => api.salesMonths(), staleTime: 5 * 60_000 });
  const lastMonth = (monthsQuery.data ?? []).map((m) => m.month).sort().pop() ?? "";

  // Caché por rango: volver a Reportes se pinta al instante; las fechas se calculan al pedir.
  const query = useQuery({
    queryKey: ["reports", range, picked],
    queryFn: async () => {
      const [from, to] = picked ? periodBounds(picked) : bounds(range);
      const [report, sales] = await Promise.all([api.report(from, to), api.listSales(from, to, 100)]);
      return { report, sales };
    },
    placeholderData: keepPreviousData,
  });
  const report: Report | null = query.data?.report ?? null;
  const sales: SaleSummary[] = query.data?.sales ?? [];
  const loading = query.isFetching;
  const load = () => void query.refetch();

  useEffect(() => {
    if (query.error) notify(String(query.error), "error");
  }, [query.error, notify]);

  const openDetail = async (sale: SaleSummary) => {
    try {
      const full = await api.getSale(sale.id);
      if (full) setDetail(full);
    } catch (err) {
      // Sin esto el error quedaba sin atrapar y el clic parecía no hacer nada.
      notify(String(err), "error");
    }
  };

  const marginPct = report && report.total_cents > 0
    ? Math.round((report.profit_cents / report.total_cents) * 100)
    : 0;

  const phone = usePhone();
  const periodControls = (
    <>
            <PeriodPicker value={picked} onChange={setPicked} />
            {RANGES.map((item) => (
              <button
                key={item.id}
                aria-pressed={!picked && range === item.id}
                onClick={() => {
                  setPicked("");
                  setRange(item.id);
                }}
                className={cn(
                  "shrink-0 rounded-lg border px-2.5 py-2 text-[12px] font-semibold transition-colors",
                  !picked && range === item.id ? "border-paper bg-paper text-ink" : "border-control-line bg-surface text-muted hover:text-paper"
                )}
              >
                {item.label}
              </button>
            ))}
    </>
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <ScreenHeader
        title="Reportes"
        subtitle="Tickets, formas de pago y productos del periodo."
        actions={!phone && <div className="flex flex-wrap items-center gap-1.5">{periodControls}</div>}
      />

      <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {loading && !report ? (
          <div className="space-y-4" aria-busy="true" aria-label="Calculando reporte">
            <StatSkeletons />
            <RowSkeletons rows={5} />
          </div>
        ) : !report ? (
          query.error ? (
            <div role="alert" className="rounded-2xl border border-danger/30 bg-danger/10 p-4 text-sm text-danger">
              <div className="font-semibold">No se pudo calcular el reporte</div>
              <p className="mt-1 text-xs">{String(query.error)}</p>
              <Button size="sm" variant="secondary" className="mt-3" onClick={load}>
                Reintentar
              </Button>
            </div>
          ) : null
        ) : report.tickets === 0 && lastMonth ? (
          // Sin ventas en el periodo pero con historia: se ofrece ir a donde sí hay.
          <Empty
            icon={<ReceiptText size={20} />}
            title="Sin ventas en este periodo"
            hint="Hay ventas en periodos anteriores."
            action={
              <Button variant="secondary" onClick={() => setPicked(lastMonth)}>
                Ver el último mes con ventas
              </Button>
            }
          />
        ) : (
          <div className="space-y-4">
            {/* Tarjetas de cifras clave */}
            <StatRow
              phone="list"
              className="grid-cols-2 lg:grid-cols-4"
              stats={[
                { label: "Total vendido", value: money(report.total_cents), hint: countLabel(report.tickets, "ticket", "tickets"), tone: "lime" },
                { label: "Ticket promedio", value: money(report.average_ticket_cents) },
                { label: "Utilidad bruta", value: money(report.profit_cents), hint: `Margen: ${marginPct}%` },
                { label: "Utilidad neta", value: money(report.net_cents), hint: `Gastos: ${money(report.expenses_cents)}`, tone: report.net_cents < 0 ? "danger" : undefined },
              ]}
            />

            <div className="grid gap-4 lg:grid-cols-2">
              <Card className="p-4">
                <div className="mb-3 flex items-center gap-2 text-sm font-semibold">
                  <TrendingUp size={16} className="text-lime" /> Ventas por día
                </div>
                <SalesChartSvg data={report.by_day} />
              </Card>

              <Card className="p-4">
                <div className="mb-3 flex items-center gap-2 text-sm font-semibold">
                  <BarChart3 size={16} className="text-lime" /> Formas de pago
                </div>
                <PaymentMethodsChart methods={report.by_method} />
              </Card>
            </div>

            <Card className="p-4">
              <div className="mb-2 text-sm font-semibold">Productos más vendidos</div>
              <TopProductsList products={report.top_products} />
            </Card>

            <Card className="overflow-hidden">
              <div className="flex items-center justify-between border-b border-line px-4 py-3">
                <div className="text-sm font-semibold">Tickets del periodo</div>
                <Badge>{sales.length}</Badge>
              </div>
              {sales.length === 0 ? (
                <Empty icon={<ReceiptText size={20} />} title="Sin ventas" hint="Los tickets registrados aparecerán aquí." />
              ) : (
                <div className="divide-y divide-line">
                  {sales.map((sale) => (
                    <button
                      key={sale.id}
                      onClick={() => void openDetail(sale)}
                      className="flex w-full items-center gap-3 px-4 py-3 text-left transition-colors hover:bg-card"
                    >
                      <div className="grid h-9 w-9 shrink-0 place-items-center rounded-lg border border-line bg-ink text-muted">
                        <ReceiptText size={15} />
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-xs font-semibold">{sale.folio}</span>
                          {sale.status === "cancelada" && <Badge tone="danger">Cancelada</Badge>}
                        </div>
                        <div className="mt-0.5 text-xs text-muted">
                          {dateTime(sale.created_at)} · {countLabel(sale.items, "artículo", "artículos")}
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-sm font-bold tabular-nums">{money(sale.total_cents)}</div>
                        <div className="text-xs uppercase text-muted">{paymentLabel(sale.payment_method)}</div>
                      </div>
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
        onCancel={() => { setDetail(null); load(); void reload(); }}
        businessName={ticket?.businessName}
        footer={ticket?.footer}
      />
      {phone && (
        <div role="group" aria-label="Periodo" className="no-scrollbar flex items-center gap-1.5 overflow-x-auto border-t border-line bg-surface px-4 py-2">
          {periodControls}
        </div>
      )}
    </div>
  );
}
