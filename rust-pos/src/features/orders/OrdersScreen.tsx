import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { AlertCircle, Clock, Plus, Search } from "lucide-react";
import { api, type OrderDetail } from "../../api";
import type { Customer, Product } from "../../bindings";
import { RowSkeletons } from "../../components/Skeleton";
import { Button, Empty, Input, cn, useToast } from "../../components/ui";
import { PhoneAction, StatRow } from "../../components/phone";
import { usePhone } from "../../lib/usePhone";
import { countLabel } from "../../lib/format";
import { AddDepositModal } from "./AddDepositModal";
import { CancelOrderModal } from "./CancelOrderModal";
import { DeliverOrderModal } from "./DeliverOrderModal";
import { NewOrderModal } from "./NewOrderModal";
import { OrderCard } from "./OrderCard";
import { dayRange, filterOrders, isDueToday, isOverdue, orderStats, type OrderTab } from "./orderRules";

export function OrdersScreen({
  products,
  customers,
  reloadBootstrap,
}: {
  products: Product[];
  customers: Customer[];
  reloadBootstrap: () => Promise<void>;
}) {
  const toast = useToast();
  // En caché: volver a Pedidos se pinta al instante y se actualiza en segundo plano.
  const ordersQuery = useQuery({ queryKey: ["orders"], queryFn: () => api.listOrders() });
  const orders: OrderDetail[] = useMemo(() => ordersQuery.data ?? [], [ordersQuery.data]);
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<OrderTab>("todos");
  const [showNew, setShowNew] = useState(false);
  const [depositOrder, setDepositOrder] = useState<OrderDetail | null>(null);
  const [deliverOrder, setDeliverOrder] = useState<OrderDetail | null>(null);
  const [cancelOrder, setCancelOrder] = useState<OrderDetail | null>(null);

  const { refetch, error: loadError } = ordersQuery;
  useEffect(() => {
    if (loadError) toast(String(loadError), "error");
  }, [loadError, toast]);

  const reloadAll = async () => {
    await refetch();
    await reloadBootstrap();
  };

  const markReady = async (orderId: string) => {
    try {
      await api.markOrderReady(orderId);
      toast("Pedido marcado como listo para entrega", "success");
      await reloadAll();
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  // El rango del día cambia solo al pasar la medianoche, no en cada render.
  const { start, end } = dayRange(new Date());
  const day = useMemo(() => ({ start, end }), [start, end]);
  const stats = useMemo(() => orderStats(orders, day), [orders, day]);
  const filtered = useMemo(() => filterOrders(orders, tab, query, day), [orders, tab, query, day]);

  const tabs: { id: OrderTab; label: string; tone: string }[] = [
    { id: "todos", label: `Todos (${orders.length})`, tone: "bg-lime text-ink" },
    { id: "hoy", label: `Vencen hoy (${stats.dueToday})`, tone: "bg-warn text-ink" },
    { id: "apartados", label: "Apartados", tone: "bg-lime text-ink" },
    { id: "encargos", label: "Encargos", tone: "bg-lime text-ink" },
    { id: "listos", label: `Listos (${stats.readyCount})`, tone: "bg-lime text-ink" },
    { id: "entregados", label: "Entregados", tone: "bg-lime text-ink" },
    { id: "cancelados", label: "Cancelados", tone: "bg-lime text-ink" },
  ];

  const phone = usePhone();

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-3 pt-3 md:px-6 md:pb-4 md:pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-xl font-bold tracking-tight">Pedidos y apartados</h1>
            <p className="hidden text-xs text-muted md:block">Control de mercancía apartada y encargos especiales de clientes</p>
          </div>
          {!phone && (
            <Button onClick={() => setShowNew(true)}>
              <Plus size={16} /> Nuevo pedido
            </Button>
          )}
        </div>

        <div className="mt-3 md:mt-4">
          <StatRow
            className="grid-cols-2 lg:grid-cols-4"
            stats={[
              { label: "Apartados activos", value: stats.layaways, hint: "Mercancía reservada" },
              { label: "Encargos activos", value: stats.specials, hint: "Artículos personalizados" },
              { label: "Listos para entrega", value: stats.readyCount, tone: "lime" },
              {
                label: "Por entregar hoy",
                value: stats.dueToday,
                tone: stats.dueToday > 0 ? "danger" : undefined,
                hint: stats.dueToday > 0 ? "Atención prioritaria" : "Al corriente",
              },
            ]}
          />
        </div>

        {stats.dueToday > 0 && tab !== "hoy" && (
          <button
            type="button"
            onClick={() => setTab("hoy")}
            className="mt-3 flex w-full items-center justify-between gap-2 rounded-xl border border-warn/30 bg-warn/10 px-4 py-2.5 text-left text-xs text-warn hover:bg-warn/15"
          >
            <span className="flex items-center gap-2">
              <AlertCircle size={16} className="shrink-0" />
              <span>
                <strong>Aviso:</strong> hay {countLabel(stats.dueToday, "pedido", "pedidos")} con entrega pactada para hoy.
              </span>
            </span>
            <span className="font-semibold underline">Ver pedidos de hoy</span>
          </button>
        )}

        <div className="mt-3 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between md:mt-4">
          <div role="tablist" aria-label="Estado de los pedidos" className="no-scrollbar flex items-center gap-1.5 overflow-x-auto pb-1 text-xs md:flex-wrap">
            {tabs.map((t) => (
              <button
                key={t.id}
                role="tab"
                aria-selected={tab === t.id}
                onClick={() => setTab(t.id)}
                className={cn(
                  "min-h-10 shrink-0 rounded-lg px-3 font-medium transition-colors",
                  tab === t.id ? t.tone : "bg-card text-muted hover:text-paper",
                )}
              >
                {t.label}
              </button>
            ))}
          </div>
          <div className="relative w-full sm:w-64">
            <Search size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
            <Input
              placeholder="Buscar pedido, cliente, nota…"
              aria-label="Buscar pedido"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className="pl-8 text-xs"
            />
          </div>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 pb-24 pt-3 md:p-6">
        {ordersQuery.isPending ? (
          <RowSkeletons rows={5} />
        ) : filtered.length === 0 ? (
          <Empty
            icon={<Clock size={32} />}
            title="Sin pedidos registrados"
            hint={query ? "No hay resultados para la búsqueda" : "Crea un apartado o encargo con el botón Nuevo pedido"}
          />
        ) : (
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            {filtered.map((order) => (
              <OrderCard
                key={order.id}
                order={order}
                dueToday={isDueToday(order.due_date, day)}
                overdue={isOverdue(order, day)}
                onReady={() => void markReady(order.id)}
                onDeposit={() => setDepositOrder(order)}
                onDeliver={() => setDeliverOrder(order)}
                onCancel={() => setCancelOrder(order)}
              />
            ))}
          </div>
        )}
      </div>

      <PhoneAction onClick={() => setShowNew(true)} icon={<Plus size={20} />}>Nuevo pedido</PhoneAction>
      <NewOrderModal
        open={showNew}
        onClose={() => setShowNew(false)}
        products={products}
        customers={customers}
        onCreated={() => void reloadAll()}
      />
      <AddDepositModal order={depositOrder} onClose={() => setDepositOrder(null)} onSaved={() => void reloadAll()} />
      <DeliverOrderModal order={deliverOrder} onClose={() => setDeliverOrder(null)} onDelivered={() => void reloadAll()} />
      <CancelOrderModal order={cancelOrder} onClose={() => setCancelOrder(null)} onCancelled={() => void reloadAll()} />
    </div>
  );
}
