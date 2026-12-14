import { useCallback, useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { RowSkeletons } from "../../components/Skeleton";
import { Plus, Search, CheckCircle2, Ban, Pencil, Calendar, Trash2 } from "lucide-react";
import { api, type PromotionItem } from "../../api";
import type { Customer, Product } from "../../bindings";
import { Badge, Button, Card, Empty, Input, useToast } from "../../components/ui";
import { FilterChips, ScreenHeader } from "../../components/ScreenHeader";
import { PhoneAction, StatRow } from "../../components/phone";
import { usePhone } from "../../lib/usePhone";
import { includesFolded, money, shortDate } from "../../lib/format";
import { DeletePromotionModal } from "./DeletePromotionModal";
import { EndPromotionModal } from "./EndPromotionModal";
import { EditPromotionModal } from "./EditPromotionModal";
import { NewPromotionModal } from "./NewPromotionModal";

type TabFilter = "todas" | "activas" | "finalizadas";

function validityText(endAt: number | null, isActive: boolean): string {
  if (!endAt) return "Sin fecha de fin";
  const label = shortDate(endAt);
  if (!isActive) return `Venció el ${label}`;
  const days = Math.ceil((endAt - Date.now()) / (24 * 60 * 60 * 1000));
  if (days < 0) return `Venció el ${label}`;
  if (days === 0) return `Vence hoy (${label})`;
  return `Hasta ${label} (${days === 1 ? "1 día" : `${days} días`})`;
}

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
  const phone = usePhone();
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<TabFilter>("activas");

  // Modals
  const [showNew, setShowNew] = useState(false);
  const [editTarget, setEditTarget] = useState<PromotionItem | null>(null);
  const [endTarget, setEndTarget] = useState<PromotionItem | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<PromotionItem | null>(null);

  const productById = useMemo(() => new Map(products.map((p) => [p.id, p])), [products]);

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

  const formatRuleSummary = (p: PromotionItem) => {
    const rule = p.rulePayload as Record<string, unknown>;
    if (p.kind === "n_por_m") {
      const buy = rule.buy ?? rule.buy_qty;
      const pay = rule.pay ?? rule.pay_qty;
      return `Lleva ${buy}, paga ${pay}`;
    }
    if (p.kind === "wholesale" || p.kind === "mayoreo") {
      const minPza = Math.round(Number(rule.min_qty_milli ?? 0) / 1000);
      const priceCents = Number(rule.wholesale_price_cents ?? 0);
      return `Desde ${minPza} pzas a ${money(priceCents)} c/u`;
    }
    if (p.kind === "customer_price" || p.kind === "precio_cliente") {
      const cid = String(rule.customer_id ?? "");
      const cust = customers.find((c) => c.id === cid);
      const priceCents = Number(rule.special_price_cents ?? 0);
      return `${cust?.name ?? cid} · ${money(priceCents)} c/u`;
    }
    return "Regla personalizada";
  };

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <ScreenHeader
        title="Promociones"
        subtitle="2×1, 3×2, mayoreo y precios por cliente."
        actions={
          !phone && (
            <Button onClick={() => setShowNew(true)}>
              <Plus size={16} /> Nueva promoción
            </Button>
          )
        }
      >
        {promotions.length > 0 && (
          <div className="mt-3 md:mt-4">
            <StatRow
              className="grid-cols-3"
              stats={[
                { label: "Total promociones", value: stats.total, hint: "registradas" },
                { label: "Activas ahora", value: stats.activas, tone: stats.activas > 0 ? "lime" : undefined, hint: "en catálogo" },
                { label: "Finalizadas", value: stats.finalizadas, hint: "histórico" },
              ]}
            />
          </div>
        )}
        <div className="mt-3 flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between md:mt-4">
          <FilterChips
            label="Filtrar promociones"
            value={tab}
            onChange={setTab}
            items={[
              // En minúscula en el texto; la ficha pone la primera letra en mayúscula al dibujarla.
              { id: "todas", label: "todas" },
              { id: "activas", label: "activas" },
              { id: "finalizadas", label: "finalizadas" },
            ]}
          />
          <div className="relative w-full sm:w-64">
            <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
            <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Buscar promoción…" className="pl-9" />
          </div>
        </div>
      </ScreenHeader>

      <div className="flex-1 space-y-4 overflow-y-auto px-4 pb-24 pt-3 md:px-6 md:py-4">
      {/* Lista de Promociones */}
      {loading ? (
        <RowSkeletons rows={4} />
      ) : filteredPromos.length === 0 ? (
        <Empty
          title="Sin promociones"
          hint={
            query
              ? "Ninguna promoción coincide con la búsqueda."
              : "Cree una promoción para aplicarla en caja."
          }
          action={
            // En el teléfono ya está «Nueva promoción» abajo a la derecha: no se repite.
            !phone && !query && (
              <Button variant="secondary" onClick={() => setShowNew(true)}>
                <Plus size={16} /> Nueva promoción
              </Button>
            )
          }
        />
      ) : (
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {filteredPromos.map((p) => {
            const linkedProducts = p.productIds
              .map((id) => productById.get(id))
              .filter((item): item is Product => Boolean(item));
            return (
              <Card key={p.id} className="flex flex-col justify-between gap-4 p-5">
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <h2 className="truncate text-base font-bold text-paper">{p.name}</h2>
                    {p.isActive ? (
                      <Badge tone="lime" className="shrink-0">
                        <CheckCircle2 size={12} /> Activa
                      </Badge>
                    ) : (
                      <Badge tone="muted" className="shrink-0">
                        <Ban size={12} /> Finalizada
                      </Badge>
                    )}
                  </div>

                  <p className="text-sm font-medium text-paper">{formatRuleSummary(p)}</p>

                  {linkedProducts.length > 0 ? (
                    <ul className="max-h-36 space-y-1 overflow-y-auto text-xs text-muted">
                      {linkedProducts.map((item) => (
                        <li key={item.id} className="truncate">
                          {item.name}
                        </li>
                      ))}
                    </ul>
                  ) : (
                    <p className="text-xs text-muted">Todo el catálogo</p>
                  )}
                </div>

                <div className="space-y-3 border-t border-line-soft pt-3">
                  <div className="flex items-center justify-between gap-2 text-xs text-muted">
                    <span className="inline-flex items-center gap-1.5 tabular-nums">
                      <Calendar size={13} aria-hidden="true" />
                      {validityText(p.endAt, p.isActive)}
                    </span>
                    <span className="tabular-nums">{shortDate(p.createdAt)}</span>
                  </div>

                  {p.isActive ? (
                    <div className="flex items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        className="h-9 flex-1"
                        onClick={() => setEditTarget(p)}
                      >
                        <Pencil size={13} className="text-lime" /> Editar
                      </Button>
                      <Button
                        variant="secondary"
                        size="sm"
                        className="h-9 flex-1"
                        onClick={() => setEndTarget(p)}
                      >
                        Finalizar
                      </Button>
                      <button
                        type="button"
                        aria-label={`Eliminar ${p.name}`}
                        title="Eliminar promoción"
                        onClick={() => setDeleteTarget(p)}
                        className="grid h-9 w-9 shrink-0 place-items-center rounded-lg border border-control-line bg-surface text-muted transition-colors hover:border-danger/30 hover:bg-danger/10 hover:text-danger"
                      >
                        <Trash2 size={15} />
                      </button>
                    </div>
                  ) : (
                    <Button
                      variant="danger"
                      size="sm"
                      className="h-9 w-full"
                      onClick={() => setDeleteTarget(p)}
                    >
                      <Trash2 size={14} /> Eliminar
                    </Button>
                  )}
                </div>
              </Card>
            );
          })}
        </div>
      )}

      </div>

      <PhoneAction onClick={() => setShowNew(true)} icon={<Plus size={20} />}>Nueva promoción</PhoneAction>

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

      {editTarget && (
        <EditPromotionModal
          open={Boolean(editTarget)}
          promo={editTarget}
          products={products}
          customers={customers}
          onClose={() => setEditTarget(null)}
          onSaved={handleReload}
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

      {deleteTarget && (
        <DeletePromotionModal
          open={Boolean(deleteTarget)}
          promo={deleteTarget}
          onClose={() => setDeleteTarget(null)}
          onDeleted={handleReload}
        />
      )}
    </div>
  );
}
