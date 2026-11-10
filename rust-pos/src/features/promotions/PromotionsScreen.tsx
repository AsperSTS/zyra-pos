import { useCallback, useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { RowSkeletons } from "../../components/Skeleton";
import { Plus, Search, Tag, CheckCircle2, Ban } from "lucide-react";
import { api, type PromotionItem } from "../../api";
import type { Customer, Product } from "../../bindings";
import { Badge, Button, Card, Empty, Input, Stat, cn, useToast } from "../../components/ui";
import { dateTime, includesFolded, money } from "../../lib/format";
import { EndPromotionModal } from "./EndPromotionModal";
import { NewPromotionModal } from "./NewPromotionModal";

type TabFilter = "todas" | "activas" | "finalizadas";

export function PromotionsScreen({
  products,
  customers,
  reloadBootstrap,
}: {
  products: Product[];
  customers: Customer[];
  reloadBootstrap: () => Promise<void>;
}) {
  const toast = useToast();
  // En caché: volver a Promociones se pinta al instante y se actualiza en segundo plano.
  const promosQuery = useQuery({ queryKey: ["promotions"], queryFn: () => api.listPromotions() });
  const promotions: PromotionItem[] = promosQuery.data ?? [];
  const loading = promosQuery.isPending;
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<TabFilter>("todas");

  // Modals
  const [showNew, setShowNew] = useState(false);
  const [endTarget, setEndTarget] = useState<PromotionItem | null>(null);

  const { refetch, error: loadError } = promosQuery;
  const loadPromos = useCallback(async () => {
    await refetch();
  }, [refetch]);

  useEffect(() => {
    if (loadError) toast(String(loadError), "error");
  }, [loadError, toast]);

  const handleReload = async () => {
    await loadPromos();
    await reloadBootstrap();
  };

  const filteredPromos = useMemo(() => {
    const q = query.trim().toLowerCase();
    return promotions.filter((p) => {
      if (tab === "activas" && !p.isActive) return false;
      if (tab === "finalizadas" && p.isActive) return false;
      if (!q) return true;
      return includesFolded(p.name, q) || includesFolded(p.kind, q);
    });
  }, [promotions, tab, query]);

  const stats = useMemo(() => {
    const total = promotions.length;
    const activas = promotions.filter((p) => p.isActive).length;
    const finalizadas = promotions.filter((p) => !p.isActive).length;
    return { total, activas, finalizadas };
  }, [promotions]);

  const formatKindBadge = (kind: string) => {
    switch (kind) {
      case "n_por_m":
        return <Badge tone="info">N por M</Badge>;
      case "wholesale":
      case "mayoreo":
        return <Badge tone="warn">Mayoreo</Badge>;
      case "customer_price":
      case "precio_cliente":
        return <Badge tone="lime">Precio Cliente</Badge>;
      default:
        return <Badge tone="muted">{kind}</Badge>;
    }
  };

  const formatRuleSummary = (p: PromotionItem) => {
    const rule = p.rulePayload as Record<string, unknown>;
    if (p.kind === "n_por_m") {
      const buy = rule.buy ?? rule.buy_qty;
      const pay = rule.pay ?? rule.pay_qty;
      return `${buy}×${pay}: lleva ${buy} y paga ${pay}`;
    }
    if (p.kind === "wholesale" || p.kind === "mayoreo") {
      const minPza = Math.round(Number(rule.min_qty_milli ?? 0) / 1000);
      const priceCents = Number(rule.wholesale_price_cents ?? 0);
      return `Desde ${minPza} piezas a ${money(priceCents)} c/u`;
    }
    if (p.kind === "customer_price" || p.kind === "precio_cliente") {
      const cid = String(rule.customer_id ?? "");
      const cust = customers.find((c) => c.id === cid);
      const priceCents = Number(rule.special_price_cents ?? 0);
      return `Cliente: ${cust?.name ?? cid} a ${money(priceCents)} c/u`;
    }
    return "Regla personalizada";
  };

  return (
    <div className="min-h-0 w-full flex-1 space-y-5 overflow-y-auto px-4 py-5 md:px-6">
      {/* Encabezado */}
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <h1 className="text-xl sm:text-2xl font-bold tracking-tight text-neutral-900 flex items-center gap-2">
            <Tag size={24} className="text-neutral-700" />
            Promociones y Descuentos
          </h1>
          <p className="text-xs sm:text-sm text-neutral-500 mt-0.5">
            2×1, 3×2, mayoreo por volumen y precios preferenciales para clientes
          </p>
        </div>
        <Button variant="primary" onClick={() => setShowNew(true)} className="self-start sm:self-auto min-h-[48px]">
          <Plus size={18} /> Nueva Promoción
        </Button>
      </div>

      {/* Métricas */}
      <div className="grid grid-cols-3 gap-3">
        <Stat label="Total Promociones" value={stats.total} hint="registradas" />
        <Stat label="Activas Ahora" value={stats.activas} tone={stats.activas > 0 ? "lime" : undefined} hint="en catálogo" />
        <Stat label="Finalizadas" value={stats.finalizadas} hint="histórico" />
      </div>

      {/* Filtros y Búsqueda */}
      <div className="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-1.5 overflow-x-auto pb-1 sm:pb-0">
          {(["todas", "activas", "finalizadas"] as TabFilter[]).map((t) => (
            <button
              key={t}
              type="button"
              onClick={() => setTab(t)}
              className={cn(
                "rounded-full px-3.5 py-1.5 text-xs font-semibold capitalize transition-colors min-h-[40px]",
                tab === t
                  ? "bg-neutral-900 text-white"
                  : "bg-neutral-100 text-neutral-600 hover:bg-neutral-200",
              )}
            >
              {t}
            </button>
          ))}
        </div>

        <div className="relative w-full sm:w-64">
          <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-neutral-400" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar promoción..."
            className="pl-9"
          />
        </div>
      </div>

      {/* Lista de Promociones */}
      {loading ? (
        <RowSkeletons rows={4} />
      ) : filteredPromos.length === 0 ? (
        <Empty
          title="No hay promociones en esta vista"
          hint={
            query
              ? "No se encontraron promociones que coincidan con la búsqueda."
              : "Activa una nueva promoción para incentivar las ventas en mostrador."
          }
          action={
            <Button variant="secondary" onClick={() => setShowNew(true)}>
              <Plus size={16} /> Crear primera promoción
            </Button>
          }
        />
      ) : (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {filteredPromos.map((p) => (
            <Card key={p.id} className="p-4 flex flex-col justify-between space-y-3.5">
              <div className="space-y-2">
                <div className="flex items-start justify-between gap-2">
                  <div className="font-bold text-sm text-neutral-900 leading-snug">{p.name}</div>
                  {p.isActive ? (
                    <Badge tone="lime" className="shrink-0 flex items-center gap-1">
                      <CheckCircle2 size={12} /> Activa
                    </Badge>
                  ) : (
                    <Badge tone="muted" className="shrink-0 flex items-center gap-1">
                      <Ban size={12} /> Finalizada
                    </Badge>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  {formatKindBadge(p.kind)}
                  <span className="text-xs text-neutral-500 font-mono">
                    {p.productIds.length > 0 ? `${p.productIds.length} producto(s)` : "Catálogo general"}
                  </span>
                </div>

                <div className="rounded-lg bg-neutral-50 p-2 text-xs font-medium text-neutral-800 border border-neutral-100">
                  {formatRuleSummary(p)}
                </div>
              </div>

              <div className="space-y-2 pt-2 border-t border-neutral-100 text-[11px] text-neutral-500">
                <div className="flex justify-between">
                  <span>Creada:</span>
                  <span>{dateTime(p.createdAt)}</span>
                </div>
                {p.endAt && (
                  <div className="flex justify-between">
                    <span>Vence:</span>
                    <span>{dateTime(p.endAt)}</span>
                  </div>
                )}
                {p.isActive && (
                  <Button
                    variant="danger"
                    size="sm"
                    className="w-full mt-2"
                    onClick={() => setEndTarget(p)}
                  >
                    Finalizar Promoción
                  </Button>
                )}
              </div>
            </Card>
          ))}
        </div>
      )}

      {/* Modales */}
      {showNew && (
        <NewPromotionModal
          open={showNew}
          products={products}
          customers={customers}
          onClose={() => setShowNew(false)}
          onCreated={handleReload}
        />
      )}

      {endTarget && (
        <EndPromotionModal
          open={Boolean(endTarget)}
          promo={endTarget}
          onClose={() => setEndTarget(null)}
          onEnded={handleReload}
        />
      )}
    </div>
  );
}
