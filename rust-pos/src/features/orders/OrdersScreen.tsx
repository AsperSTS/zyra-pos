import { useCallback, useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { RowSkeletons } from "../../components/Skeleton";
import { AlertCircle, Calendar, CheckCircle2, Clock, Plus, Search } from "lucide-react";
import { api, type OrderDetail, type OrderItem } from "../../api";
import type { Customer, Product } from "../../bindings";
import { Badge, Button, Card, Empty, Input, Stat, cn, useToast } from "../../components/ui";
import { dateTime, includesFolded, money } from "../../lib/format";
import { AddDepositModal } from "./AddDepositModal";
import { CancelOrderModal } from "./CancelOrderModal";
import { DeliverOrderModal } from "./DeliverOrderModal";
import { NewOrderModal } from "./NewOrderModal";

type OrderTab = "todos" | "hoy" | "apartados" | "encargos" | "listos" | "entregados" | "cancelados";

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
  const orders: OrderDetail[] = ordersQuery.data ?? [];
  const loading = ordersQuery.isPending;
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<OrderTab>("todos");

  // Modals
  const [showNew, setShowNew] = useState(false);
  const [depositOrder, setDepositOrder] = useState<OrderDetail | null>(null);
  const [deliverOrderTarget, setDeliverOrderTarget] = useState<OrderDetail | null>(null);
  const [cancelOrderTarget, setCancelOrderTarget] = useState<OrderDetail | null>(null);

  const { refetch, error: loadError } = ordersQuery;
  const loadOrders = useCallback(async () => {
    await refetch();
  }, [refetch]);

  useEffect(() => {
    if (loadError) toast(String(loadError), "error");
  }, [loadError, toast]);

  const handleReload = async () => {
    await loadOrders();
    await reloadBootstrap();
  };

  const handleMarkReady = async (orderId: string) => {
    try {
      await api.markOrderReady(orderId);
      toast("Pedido marcado como listo para entrega", "success");
      await handleReload();
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  // Cálculo de pedidos que vencen hoy
  const todayStart = new Date();
  todayStart.setHours(0, 0, 0, 0);
  const todayEnd = new Date();
  todayEnd.setHours(23, 59, 59, 999);
  const startMs = todayStart.getTime();
  const endMs = todayEnd.getTime();

  const isDueToday = (d?: number | null) => Boolean(d && d >= startMs && d <= endMs);
  const isOverdue = (d?: number | null, status?: string) =>
    Boolean(d && d < startMs && (status === "pending" || status === "ready"));

  const stats = useMemo(() => {
    let layaways = 0;
    let specials = 0;
    let dueToday = 0;
    let readyCount = 0;

    for (const o of orders) {
      if (o.status === "pending" || o.status === "ready") {
        if (o.kind === "layaway") layaways++;
        else specials++;
        if (isDueToday(o.due_date)) dueToday++;
        if (o.status === "ready") readyCount++;
      }
    }
    return { layaways, specials, dueToday, readyCount };
  }, [orders, startMs, endMs]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return orders.filter((o) => {
      // Filtro de pestaña
      if (tab === "hoy" && !isDueToday(o.due_date)) return false;
      if (tab === "apartados" && o.kind !== "layaway") return false;
      if (tab === "encargos" && o.kind !== "special_order") return false;
      if (tab === "listos" && o.status !== "ready") return false;
      if (tab === "entregados" && o.status !== "delivered") return false;
      if (tab === "cancelados" && o.status !== "cancelled") return false;

      // Filtro de búsqueda
      if (!q) return true;
      return (
        includesFolded(o.customer_name, q) ||
        o.customer_phone.includes(q) ||
        includesFolded(o.id, q) ||
        includesFolded(o.note, q) ||
        o.items.some((i: OrderItem) => includesFolded(i.name, q))
      );
    });
  }, [orders, tab, query, startMs, endMs]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Cabecera */}
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-xl font-bold tracking-tight">Pedidos y Apartados</h1>
            <p className="text-xs text-muted">
              Control de mercancía apartada y encargos especiales de clientes
            </p>
          </div>
          <Button onClick={() => setShowNew(true)}>
            <Plus size={16} /> Nuevo Pedido
          </Button>
        </div>

        {/* Métricas rápidas */}
        <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
          <Stat label="Apartados activos" value={stats.layaways} hint="Mercancía reservada" />
          <Stat label="Encargos activos" value={stats.specials} hint="Artículos personalizados" />
          <Stat label="Listos para entrega" value={stats.readyCount} tone="lime" />
          <Stat
            label="Por entregar hoy"
            value={stats.dueToday}
            tone={stats.dueToday > 0 ? "danger" : undefined}
            hint={stats.dueToday > 0 ? "Atención prioritaria" : "Al corriente"}
          />
        </div>

        {/* Aviso de pedidos que vencen hoy */}
        {stats.dueToday > 0 && tab !== "hoy" && (
          <div
            onClick={() => setTab("hoy")}
            className="mt-3 flex items-center justify-between gap-2 rounded-xl border border-amber/30 bg-amber/10 px-4 py-2.5 text-xs text-amber cursor-pointer hover:bg-amber/15 transition-colors"
          >
            <div className="flex items-center gap-2">
              <AlertCircle size={16} className="shrink-0" />
              <span>
                <strong>Aviso:</strong> Hay {stats.dueToday} encargo(s) o apartado(s) con entrega
                pactada para hoy.
              </span>
            </div>
            <span className="font-semibold underline">Ver pedidos de hoy →</span>
          </div>
        )}

        {/* Pestañas y Búsqueda */}
        <div className="mt-4 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex flex-wrap items-center gap-1.5 overflow-x-auto pb-1 text-xs">
            <button
              onClick={() => setTab("todos")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "todos" ? "bg-lime text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Todos ({orders.length})
            </button>
            <button
              onClick={() => setTab("hoy")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "hoy" ? "bg-amber text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Vencen hoy ({stats.dueToday})
            </button>
            <button
              onClick={() => setTab("apartados")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "apartados" ? "bg-lime text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Apartados
            </button>
            <button
              onClick={() => setTab("encargos")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "encargos" ? "bg-lime text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Encargos
            </button>
            <button
              onClick={() => setTab("listos")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "listos" ? "bg-lime text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Listos ({stats.readyCount})
            </button>
            <button
              onClick={() => setTab("entregados")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "entregados" ? "bg-lime text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Entregados
            </button>
            <button
              onClick={() => setTab("cancelados")}
              className={cn("rounded-lg px-3 py-1.5 font-medium transition-colors", tab === "cancelados" ? "bg-lime text-ink" : "bg-card text-muted hover:text-paper")}
            >
              Cancelados
            </button>
          </div>

          <div className="relative w-full sm:w-64">
            <Search size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
            <Input
              placeholder="Buscar pedido, cliente, nota..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className="pl-8 text-xs"
            />
          </div>
        </div>
      </div>

      {/* Lista de Pedidos */}
      <div className="flex-1 overflow-y-auto p-4 md:p-6">
        {loading ? (
          <RowSkeletons rows={5} />
        ) : filtered.length === 0 ? (
          <Empty
            icon={<Clock size={32} />}
            title="Sin pedidos registrados"
            hint={query ? "No hay resultados para la búsqueda" : "Crea un apartado o encargo con el botón superior"}
          />
        ) : (
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
            {filtered.map((order) => {
              const dueToday = isDueToday(order.due_date);
              const overdue = isOverdue(order.due_date, order.status);

              return (
                <Card
                  key={order.id}
                  className={`p-4 flex flex-col justify-between gap-3 border ${
                    dueToday && (order.status === "pending" || order.status === "ready")
                      ? "border-amber/50 bg-amber/[0.02]"
                      : ""
                  }`}
                >
                  <div>
                    {/* Header de la tarjeta */}
                    <div className="flex items-start justify-between gap-2 mb-2">
                      <div className="flex items-center gap-2">
                        <Badge tone={order.kind === "layaway" ? "lime" : "muted"}>
                          {order.kind === "layaway" ? "Apartado" : "Encargo"}
                        </Badge>
                        <Badge
                          tone={
                            order.status === "ready"
                              ? "lime"
                              : order.status === "delivered"
                              ? "muted"
                              : order.status === "cancelled"
                              ? "danger"
                              : "muted"
                          }
                        >
                          {order.status === "ready"
                            ? "Listo para entrega"
                            : order.status === "delivered"
                            ? "Entregado"
                            : order.status === "cancelled"
                            ? "Cancelado"
                            : "Pendiente"}
                        </Badge>
                        {dueToday && (order.status === "pending" || order.status === "ready") && (
                          <Badge tone="danger">VENCE HOY</Badge>
                        )}
                        {overdue && <Badge tone="danger">VENCIDO</Badge>}
                      </div>
                      <span className="text-[10px] text-muted font-mono">
                        {dateTime(order.created_at)}
                      </span>
                    </div>

                    {/* Cliente y fecha pactada */}
                    <div className="flex items-baseline justify-between mb-2">
                      <div className="text-sm font-bold text-paper">
                        {order.customer_name}{" "}
                        {order.customer_phone && (
                          <span className="text-xs font-normal text-muted">
                            ({order.customer_phone})
                          </span>
                        )}
                      </div>
                      {order.due_date && (
                        <div className="flex items-center gap-1 text-xs text-muted">
                          <Calendar size={13} />
                          <span>Entrega: {new Date(order.due_date).toLocaleDateString("es-MX")}</span>
                        </div>
                      )}
                    </div>

                    {/* Lista de artículos */}
                    <div className="rounded-xl border border-line bg-surface/50 p-2.5 mb-2 text-xs space-y-1">
                      {order.items.map((it: OrderItem, idx: number) => (
                        <div key={idx} className="flex justify-between text-paper">
                          <span>
                            {it.qty_milli / 1000} × {it.name}
                          </span>
                          <span className="text-muted font-mono">{money(it.subtotal_cents)}</span>
                        </div>
                      ))}
                    </div>

                    {/* Notas */}
                    {order.note && (
                      <p className="text-xs text-muted italic mb-2">"{order.note}"</p>
                    )}

                    {/* Resumen financiero */}
                    <div className="grid grid-cols-3 gap-2 rounded-xl bg-card p-2.5 border border-line text-xs">
                      <div>
                        <div className="text-muted text-[10px]">Total</div>
                        <div className="font-semibold text-paper">{money(order.total_cents)}</div>
                      </div>
                      <div>
                        <div className="text-muted text-[10px]">Anticipo</div>
                        <div className="font-semibold text-muted">{money(order.deposit_cents)}</div>
                      </div>
                      <div>
                        <div className="text-muted text-[10px]">Saldo</div>
                        <div
                          className={`font-bold ${
                            order.balance_cents > 0 ? "text-lime" : "text-muted"
                          }`}
                        >
                          {money(order.balance_cents)}
                        </div>
                      </div>
                    </div>
                  </div>

                  {/* Acciones */}
                  <div className="flex flex-wrap items-center justify-end gap-2 border-t border-line pt-3">
                    {order.status === "pending" && (
                      <>
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => void handleMarkReady(order.id)}
                        >
                          <CheckCircle2 size={14} /> Marcar listo
                        </Button>
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => setDepositOrder(order)}
                        >
                          Abonar
                        </Button>
                        <Button
                          size="sm"
                          variant="primary"
                          onClick={() => setDeliverOrderTarget(order)}
                        >
                          Entregar y cobrar
                        </Button>
                        <Button
                          size="sm"
                          variant="danger"
                          onClick={() => setCancelOrderTarget(order)}
                        >
                          Cancelar
                        </Button>
                      </>
                    )}

                    {order.status === "ready" && (
                      <>
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => setDepositOrder(order)}
                        >
                          Abonar
                        </Button>
                        <Button
                          size="sm"
                          variant="primary"
                          onClick={() => setDeliverOrderTarget(order)}
                        >
                          <CheckCircle2 size={14} /> Entregar y cobrar
                        </Button>
                        <Button
                          size="sm"
                          variant="danger"
                          onClick={() => setCancelOrderTarget(order)}
                        >
                          Cancelar
                        </Button>
                      </>
                    )}

                    {order.status === "delivered" && (
                      <span className="text-xs text-muted">
                        Entregado {order.delivered_at ? dateTime(order.delivered_at) : ""}
                      </span>
                    )}

                    {order.status === "cancelled" && (
                      <span className="text-xs text-danger">
                        Cancelado {order.cancelled_at ? dateTime(order.cancelled_at) : ""}:{" "}
                        {order.cancel_reason}
                      </span>
                    )}
                  </div>
                </Card>
              );
            })}
          </div>
        )}
      </div>

      {/* Modales */}
      <NewOrderModal
        open={showNew}
        onClose={() => setShowNew(false)}
        products={products}
        customers={customers}
        onCreated={() => void handleReload()}
      />

      <AddDepositModal
        order={depositOrder}
        onClose={() => setDepositOrder(null)}
        onSaved={() => void handleReload()}
      />

      <DeliverOrderModal
        order={deliverOrderTarget}
        onClose={() => setDeliverOrderTarget(null)}
        onDelivered={() => void handleReload()}
      />

      <CancelOrderModal
        order={cancelOrderTarget}
        onClose={() => setCancelOrderTarget(null)}
        onCancelled={() => void handleReload()}
      />
    </div>
  );
}
