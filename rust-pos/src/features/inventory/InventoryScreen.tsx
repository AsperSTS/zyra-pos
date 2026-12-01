import { useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AlertTriangle, Barcode, Boxes, PackagePlus, Pencil, Plus, Search } from "lucide-react";
import { money, qty } from "../../lib/format";
import type { Product } from "../../bindings";
import { useInventorySummary, useProductsInfinite } from "../../hooks";
import { api, type InventoryFilter } from "../../api";
import { ProductModal } from "./ProductModal";
import { StockEntryModal } from "./StockEntryModal";
import { ConflictResolutionModal } from "./ConflictResolutionModal";
import { LabelsModal } from "./LabelsModal";
import { Badge, Button, Card, Empty, Input, Spinner, cn } from "../../components/ui";
import { FilterChips, ScreenHeader } from "../../components/ScreenHeader";
import { PhoneAction, StatRow } from "../../components/phone";
import { usePhone } from "../../lib/usePhone";
import { ProductActionsSheet, ProductRowPhone } from "./ProductRowPhone";
import { RowSkeletons } from "../../components/Skeleton";

/** Columnas de la tabla de escritorio; el encabezado y cada fila usan la misma rejilla. */
const COLUMNS = "grid grid-cols-[8.5rem_minmax(0,1fr)_9rem_6rem_6rem_7rem_11.5rem] items-center gap-4";

type Filter = "todos" | "bajo" | "sobregiro" | "conflictos" | "inactivos";

export function InventoryScreen({ products: initialProducts, reload }: { products: Product[]; reload: () => Promise<void> }) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("todos");
  const [productModalOpen, setProductModalOpen] = useState(false);
  const [editingProduct, setEditingProduct] = useState<Product | null>(null);
  const [stockProduct, setStockProduct] = useState<Product | null>(null);
  const [actionsProduct, setActionsProduct] = useState<Product | null>(null);
  const phone = usePhone();
  const newProduct = () => {
    setEditingProduct(null);
    setProductModalOpen(true);
  };
  const [labelsModalOpen, setLabelsModalOpen] = useState(false);
  const [conflicts, setConflicts] = useState<Array<{ barcode: string; product_count: number }>>([]);
  const [conflictsError, setConflictsError] = useState("");
  const [selectedConflictBarcode, setSelectedConflictBarcode] = useState<string | null>(null);

  const loadConflicts = () => {
    setConflictsError("");
    api
      .listCodeConflicts()
      .then(setConflicts)
      .catch((err) => {
        // Un fallo no es «sin conflictos»: se dice, para no dar por buenos los códigos sin saberlo.
        setConflicts([]);
        setConflictsError(String(err));
      });
  };

  useEffect(() => {
    loadConflicts();
  }, []);

  // Búsqueda, filtros y totales los resuelve el núcleo sobre todo el catálogo; aquí solo se
  // muestran las páginas que ya llegaron.
  const serverFilter: InventoryFilter = filter === "todos" || filter === "conflictos" ? "" : filter;
  const { data, isLoading, error, refetch, fetchNextPage, hasNextPage, isFetchingNextPage } = useProductsInfinite(
    query.trim(),
    serverFilter,
    50,
  );
  const summary = useInventorySummary();

  const allProducts = useMemo(() => {
    if (data?.pages) return data.pages.flat();
    return isLoading && !query.trim() && serverFilter === "" ? initialProducts : [];
  }, [data, isLoading, initialProducts, query, serverFilter]);

  const filtered = filter === "conflictos" ? [] : allProducts;

  // Mientras llegan los totales (o si fallan) se muestra «—», no ceros que parecerían una tienda vacía.
  const ready = Boolean(summary.data);
  const totals = {
    count: ready ? summary.data?.count ?? 0 : "—",
    value: ready ? money(summary.data?.value_cents ?? 0) : "—",
    low: ready ? summary.data?.low ?? 0 : "—",
    oversold: ready ? summary.data?.oversold ?? 0 : "—",
  };

  const parentRef = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => (phone ? 76 : 52),
    overscan: 5,
  });

  const virtualItems = virtualizer.getVirtualItems();
  useEffect(() => {
    const last = virtualItems[virtualItems.length - 1];
    if (last && last.index >= filtered.length - 1 && hasNextPage && !isFetchingNextPage) {
      void fetchNextPage();
    }
  }, [virtualItems, filtered.length, hasNextPage, isFetchingNextPage, fetchNextPage]);

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <ScreenHeader
        title="Inventario"
        subtitle="Existencias, costos y precios de los productos."
        actions={
          <>
            <Button variant="secondary" onClick={() => setLabelsModalOpen(true)}>
              <Barcode size={16} /> Etiquetas y códigos
            </Button>
            {!phone && (
              <Button onClick={newProduct}>
                <Plus size={16} /> Nuevo producto
              </Button>
            )}
          </>
        }
      >
        {conflicts.length > 0 && (
          <div className="mt-3 flex items-center justify-between rounded-xl border border-danger/40 bg-danger/10 px-3 py-2 text-xs text-danger">
            <span className="flex items-center gap-1.5 font-semibold">
              <AlertTriangle size={14} /> {conflicts.length === 1 ? "Hay 1 código en conflicto" : `Hay ${conflicts.length} códigos en conflicto`}
            </span>
            <Button size="sm" variant="secondary" onClick={() => setFilter("conflictos")}>
              Ver conflictos
            </Button>
          </div>
        )}

        <div className="mt-3 md:mt-4">
          <StatRow
            compact={phone}
            className="grid-cols-2 lg:grid-cols-4"
            stats={[
              { label: "Productos activos", value: totals.count, hint: "En catálogo" },
              { label: "Valor a costo", value: totals.value, hint: "Costo × existencia" },
              {
                label: "Bajo mínimo",
                value: totals.low,
                hint: typeof totals.low === "number" && totals.low > 0 ? "Requieren reposición" : "Nivel correcto",
                tone: typeof totals.low === "number" && totals.low > 0 ? "warn" : undefined,
              },
              {
                label: "En sobregiro",
                value: totals.oversold,
                hint: typeof totals.oversold === "number" && totals.oversold > 0 ? "Existencia negativa" : "Sin negativos",
                tone: typeof totals.oversold === "number" && totals.oversold > 0 ? "danger" : undefined,
              },
            ]}
          />
        </div>

        <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:items-center md:mt-4">
          <div className="relative flex-1 sm:max-w-md">
            <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
            <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Buscar por nombre, código o categoría…" className="pl-9" />
          </div>
          <FilterChips
            label="Filtrar productos"
            value={filter}
            onChange={setFilter}
            items={[
              { id: "todos", label: "Todos" },
              { id: "bajo", label: "Bajo mínimo" },
              { id: "sobregiro", label: "Sobregiro" },
              { id: "conflictos", label: `Conflictos (${conflicts.length})` },
              { id: "inactivos", label: "Inactivos" },
            ]}
          />
        </div>
      </ScreenHeader>

      <div className="flex min-h-0 flex-1 flex-col px-4 pb-24 pt-3 md:px-6 md:py-4">
        {filter === "conflictos" ? (
          <div ref={parentRef} className="flex-1 space-y-3 overflow-y-auto">
            {conflictsError ? (
              <div role="alert" className="rounded-2xl border border-danger/30 bg-danger/10 p-4 text-sm text-danger">
                <div className="font-semibold">No se pudieron revisar los códigos en conflicto</div>
                <p className="mt-1 text-xs">{conflictsError}</p>
                <Button size="sm" variant="secondary" className="mt-3" onClick={loadConflicts}>
                  Reintentar
                </Button>
              </div>
            ) : conflicts.length === 0 ? (
              <Empty title="Sin conflictos" hint="Todos los códigos de barra están asignados unívocamente." />
            ) : (
              conflicts.map((c) => (
                <Card key={c.barcode} className="flex items-center justify-between p-3.5">
                  <div>
                    <div className="font-mono text-sm font-bold text-lime">{c.barcode}</div>
                    <div className="text-xs text-muted">{c.product_count} productos comparten este código</div>
                  </div>
                  <Button size="sm" onClick={() => setSelectedConflictBarcode(c.barcode)}>Resolver</Button>
                </Card>
              ))
            )}
          </div>
        ) : isLoading && filtered.length === 0 ? (
          <RowSkeletons />
        ) : error && filtered.length === 0 ? (
          <div role="alert" className="rounded-2xl border border-danger/30 bg-danger/10 p-4 text-sm text-danger">
            <div className="font-semibold">No se pudo cargar el inventario</div>
            <p className="mt-1 text-xs">{String(error)}</p>
            <Button size="sm" variant="secondary" className="mt-3" onClick={() => void Promise.all([refetch(), summary.refetch()])}>
              Reintentar
            </Button>
          </div>
        ) : filtered.length === 0 ? (
          <Empty
            icon={<Boxes size={20} />}
            title="Sin productos que mostrar"
            hint={query ? "Ningún producto coincide con la búsqueda." : "Cree el primer producto para empezar a vender."}
            action={!query && !phone ? <Button onClick={newProduct}><Plus size={16} /> Nuevo producto</Button> : undefined}
          />
        ) : phone ? (
          <div ref={parentRef} className="flex-1 overflow-y-auto">
            <div style={{ height: `${virtualizer.getTotalSize()}px`, width: "100%", position: "relative" }}>
              {virtualizer.getVirtualItems().map((vRow) => {
                const product = filtered[vRow.index];
                if (!product) return null;
                return (
                  <div
                    key={product.id || vRow.key}
                    data-index={vRow.index}
                    ref={virtualizer.measureElement}
                    style={{ position: "absolute", top: 0, left: 0, width: "100%", transform: `translateY(${vRow.start}px)`, paddingBottom: "8px" }}
                  >
                    <ProductRowPhone product={product} onOpen={setActionsProduct} />
                  </div>
                );
              })}
            </div>
          </div>
        ) : (
          <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border border-line bg-surface">
            <div className={cn(COLUMNS, "border-b border-line bg-ink/40 px-5 py-3 text-xs font-semibold uppercase tracking-wider text-muted")} aria-hidden="true">
              <span>Código</span>
              <span>Producto</span>
              <span>Categoría</span>
              <span className="text-right">Costo</span>
              <span className="text-right">Precio</span>
              <span className="text-right">Existencia</span>
              <span className="text-right">Acciones</span>
            </div>
            <div ref={parentRef} className="flex-1 overflow-y-auto">
              <div style={{ height: `${virtualizer.getTotalSize()}px`, width: "100%", position: "relative" }}>
                {virtualizer.getVirtualItems().map((vRow) => {
                  const product = filtered[vRow.index];
                  if (!product) return null;
                  const low = product.stock_milli >= 0 && product.stock_milli < product.stock_min_milli;
                  const oversold = product.stock_milli < 0;
                  const emptyStock = product.stock_milli === 0;
                  return (
                    <div
                      key={product.id || vRow.key}
                      data-index={vRow.index}
                      ref={virtualizer.measureElement}
                      style={{ position: "absolute", top: 0, left: 0, width: "100%", transform: `translateY(${vRow.start}px)` }}
                    >
                      <div className={cn(COLUMNS, "h-[52px] border-b border-line-soft px-5 transition-colors hover:bg-ink/40")}>
                        <span className="truncate font-mono text-[13px] text-muted">
                          {product.barcode || product.internal_code || "—"}
                        </span>
                        <span className="flex min-w-0 items-center gap-2">
                          <span className="truncate text-sm font-semibold text-paper">{product.name}</span>
                          {!product.active && <Badge>Inactivo</Badge>}
                          {oversold && <Badge tone="danger"><AlertTriangle size={10} /> Sobregiro</Badge>}
                          {low && <Badge tone="warn">Bajo mínimo</Badge>}
                        </span>
                        <span className="min-w-0">
                          {product.category ? (
                            <span className="inline-block max-w-full truncate rounded-md bg-ink/60 px-2 py-0.5 text-xs font-medium text-muted">
                              {product.category}
                            </span>
                          ) : (
                            <span className="text-sm text-muted">—</span>
                          )}
                        </span>
                        <span className="text-right text-sm tabular-nums text-muted">
                          {product.cost_cents == null ? "—" : money(product.cost_cents)}
                        </span>
                        <span className="text-right text-sm font-semibold tabular-nums text-paper">
                          {money(product.price_cents)}
                        </span>
                        <span
                          className={cn(
                            "text-right text-sm font-semibold tabular-nums",
                            oversold ? "text-danger" : low ? "text-warn" : emptyStock ? "text-muted" : "text-paper",
                          )}
                        >
                          {qty(product.stock_milli)}{" "}
                          <span className="text-xs font-normal text-muted">{product.unit}</span>
                        </span>
                        <span className="flex justify-end gap-1.5">
                          <button
                            type="button"
                            onClick={() => setStockProduct(product)}
                            aria-label={`Entrada de stock de ${product.name}`}
                            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-control-line bg-surface px-2.5 text-xs font-semibold text-paper transition-colors hover:bg-good-soft hover:text-good hover:border-good/30"
                          >
                            <PackagePlus size={14} className="shrink-0 text-good" aria-hidden="true" />
                            <span>Entrada</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => { setEditingProduct(product); setProductModalOpen(true); }}
                            aria-label={`Editar ${product.name}`}
                            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-control-line bg-surface px-2.5 text-xs font-semibold text-paper transition-colors hover:bg-ink"
                          >
                            <Pencil size={13} className="shrink-0 text-lime" aria-hidden="true" />
                            <span>Editar</span>
                          </button>
                        </span>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        )}
        {isFetchingNextPage && <div className="py-2 text-center text-xs text-muted"><Spinner /> Cargando más productos…</div>}
      </div>

      <PhoneAction onClick={newProduct} icon={<Plus size={20} />}>Nuevo producto</PhoneAction>
      <ProductActionsSheet
        product={actionsProduct}
        onClose={() => setActionsProduct(null)}
        onStock={setStockProduct}
        onEdit={(p) => { setEditingProduct(p); setProductModalOpen(true); }}
      />
      <ProductModal open={productModalOpen} onClose={() => setProductModalOpen(false)} product={editingProduct} onSaved={() => void reload()} />
      <StockEntryModal open={Boolean(stockProduct)} onClose={() => setStockProduct(null)} product={stockProduct} onSaved={() => void reload()} />
      <ConflictResolutionModal open={Boolean(selectedConflictBarcode)} onClose={() => setSelectedConflictBarcode(null)} barcode={selectedConflictBarcode} onResolved={() => { loadConflicts(); void reload(); }} />
      <LabelsModal open={labelsModalOpen} onClose={() => setLabelsModalOpen(false)} products={allProducts} onReloadRequested={reload} />
    </div>
  );
}
