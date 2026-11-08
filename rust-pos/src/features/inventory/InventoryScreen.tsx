import { useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AlertTriangle, ArrowDownUp, Barcode, Boxes, Pencil, Plus, Search } from "lucide-react";
import { money, qty } from "../../lib/format";
import type { Product } from "../../bindings";
import { useProductsInfinite } from "../../hooks";
import { api } from "../../api";
import { ProductModal } from "./ProductModal";
import { StockEntryModal } from "./StockEntryModal";
import { ConflictResolutionModal } from "./ConflictResolutionModal";
import { LabelsModal } from "./LabelsModal";
import { Badge, Button, Card, Empty, Input, Spinner, Stat, cn } from "../../components/ui";

type Filter = "todos" | "bajo" | "sobregiro" | "conflictos" | "inactivos";

export function InventoryScreen({ products: initialProducts, reload }: { products: Product[]; reload: () => Promise<void> }) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("todos");
  const [productModalOpen, setProductModalOpen] = useState(false);
  const [editingProduct, setEditingProduct] = useState<Product | null>(null);
  const [stockProduct, setStockProduct] = useState<Product | null>(null);
  const [labelsModalOpen, setLabelsModalOpen] = useState(false);
  const [conflicts, setConflicts] = useState<Array<{ barcode: string; product_count: number }>>([]);
  const [selectedConflictBarcode, setSelectedConflictBarcode] = useState<string | null>(null);

  const loadConflicts = () => {
    api.listCodeConflicts().then(setConflicts).catch(() => setConflicts([]));
  };

  useEffect(() => {
    loadConflicts();
  }, []);

  const { data, fetchNextPage, hasNextPage, isFetchingNextPage } = useProductsInfinite(query.trim(), filter === "inactivos", 50);

  const allProducts = useMemo(() => {
    if (data?.pages && data.pages.length > 0) {
      const flattened = data.pages.flat();
      if (flattened.length > 0) return flattened;
    }
    return initialProducts;
  }, [data, initialProducts]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return allProducts.filter((product) => {
      if (filter === "inactivos" && product.active) return false;
      if (filter !== "inactivos" && !product.active) return false;
      if (filter === "bajo" && product.stock_milli >= product.stock_min_milli) return false;
      if (filter === "sobregiro" && product.stock_milli >= 0) return false;
      if (filter === "conflictos") return false;
      if (!needle) return true;
      return (
        product.name.toLowerCase().includes(needle) ||
        product.barcode.includes(needle) ||
        (product.internal_code || "").includes(needle) ||
        product.category.toLowerCase().includes(needle)
      );
    });
  }, [allProducts, query, filter]);

  const totals = useMemo(() => {
    const active = allProducts.filter((p) => p.active);
    let value = 0;
    let low = 0;
    let oversold = 0;
    for (const p of active) {
      value += ((p.cost_cents ?? 0) * p.stock_milli) / 1000;
      if (p.stock_milli < p.stock_min_milli) low += 1;
      if (p.stock_milli < 0) oversold += 1;
    }
    return { value, low, oversold, count: active.length };
  }, [allProducts]);

  const parentRef = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 125,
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
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Inventario</h1>
            <p className="text-xs text-muted">El stock se deriva de movimientos; nunca se edita a mano.</p>
          </div>
          <div className="flex items-center gap-2">
            <Button variant="secondary" onClick={() => setLabelsModalOpen(true)}>
              <Barcode size={16} /> Etiquetas y códigos
            </Button>
            <Button onClick={() => { setEditingProduct(null); setProductModalOpen(true); }}>
              <Plus size={16} /> Nuevo producto
            </Button>
          </div>
        </div>

        {conflicts.length > 0 && (
          <div className="mt-3 flex items-center justify-between rounded-xl border border-danger/40 bg-danger/10 px-3 py-2 text-xs text-danger">
            <span className="flex items-center gap-1.5 font-semibold">
              <AlertTriangle size={14} /> Hay {conflicts.length} código(s) en conflicto (R57)
            </span>
            <Button size="sm" variant="secondary" onClick={() => setFilter("conflictos")}>
              Ver conflictos
            </Button>
          </div>
        )}

        <div className="mt-4 grid grid-cols-2 gap-2.5 lg:grid-cols-4">
          <Stat label="Productos activos" value={totals.count} />
          <Stat label="Valor a costo" value={money(totals.value)} hint="costo × stock" />
          <Stat label="Bajo mínimo" value={totals.low} tone={totals.low > 0 ? "warn" : undefined} />
          <Stat label="En sobregiro" value={totals.oversold} tone={totals.oversold > 0 ? "danger" : undefined} />
        </div>

        <div className="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center">
          <div className="relative flex-1">
            <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
            <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Buscar por nombre, código o categoría…" className="pl-9" />
          </div>
          <div className="no-scrollbar -mx-1 flex gap-1.5 overflow-x-auto px-1">
            {(["todos", "bajo", "sobregiro", "conflictos", "inactivos"] as Filter[]).map((f) => (
              <button
                key={f}
                onClick={() => setFilter(f)}
                className={cn(
                  "shrink-0 rounded-lg border px-2.5 py-2 text-[12px] font-semibold transition-colors",
                  filter === f ? "border-lime/40 bg-lime/10 text-lime" : "border-line bg-card text-muted hover:text-paper"
                )}
              >
                {f === "todos" ? "Todos" : f === "bajo" ? "Bajo mínimo" : f === "sobregiro" ? "Sobregiro" : f === "conflictos" ? `Conflictos (${conflicts.length})` : "Inactivos"}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div ref={parentRef} className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {filter === "conflictos" ? (
          <div className="space-y-3">
            {conflicts.length === 0 ? (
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
        ) : filtered.length === 0 ? (
          <Empty
            icon={<Boxes size={20} />}
            title="Sin productos que mostrar"
            hint={query ? "Ningún producto coincide con la búsqueda." : "Crea el primer producto para empezar a vender."}
            action={!query ? <Button onClick={() => { setEditingProduct(null); setProductModalOpen(true); }}><Plus size={16} /> Nuevo producto</Button> : undefined}
          />
        ) : (
          <div style={{ height: `${virtualizer.getTotalSize()}px`, width: "100%", position: "relative" }}>
            {virtualizer.getVirtualItems().map((vRow) => {
              const product = filtered[vRow.index];
              if (!product) return null;
              const low = product.stock_milli >= 0 && product.stock_milli < product.stock_min_milli;
              const oversold = product.stock_milli < 0;
              return (
                <div key={product.id || vRow.key} data-index={vRow.index} ref={virtualizer.measureElement} style={{ position: "absolute", top: 0, left: 0, width: "100%", transform: `translateY(${vRow.start}px)`, paddingBottom: "8px" }}>
                  <Card className="px-3 py-3">
                    <div className="flex items-start gap-3">
                      <div className="grid h-10 w-10 shrink-0 place-items-center rounded-xl border border-line bg-ink text-[11px] font-bold text-muted">
                        {product.internal_code || "—"}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate text-sm font-semibold">{product.name}</span>
                          {!product.active && <Badge>Inactivo</Badge>}
                          {oversold && <Badge tone="danger"><AlertTriangle size={10} /> Sobregiro</Badge>}
                          {low && <Badge tone="warn">Bajo mínimo</Badge>}
                        </div>
                        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted">
                          <span className="font-mono">{product.barcode || "sin código"}</span>
                          {product.category && <span>{product.category}</span>}
                          <span>mín. {qty(product.stock_min_milli)}</span>
                          {product.cost_cents != null && <span>costo {money(product.cost_cents)}</span>}
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-sm font-semibold tabular-nums">{money(product.price_cents)}</div>
                        <div className={cn("text-[13px] font-semibold tabular-nums", oversold ? "text-danger" : low ? "text-warn" : "text-muted")}>
                          {qty(product.stock_milli)} {product.unit}
                        </div>
                      </div>
                    </div>
                    <div className="mt-2.5 flex items-center justify-end gap-1.5">
                      <Button variant="ghost" size="sm" onClick={() => setStockProduct(product)}>
                        <ArrowDownUp size={14} /> Entrada de stock
                      </Button>
                      <Button variant="ghost" size="sm" onClick={() => { setEditingProduct(product); setProductModalOpen(true); }}>
                        <Pencil size={14} /> Editar
                      </Button>
                    </div>
                  </Card>
                </div>
              );
            })}
          </div>
        )}
        {isFetchingNextPage && <div className="py-2 text-center text-xs text-muted"><Spinner /> Cargando más productos…</div>}
      </div>

      <ProductModal open={productModalOpen} onClose={() => setProductModalOpen(false)} product={editingProduct} onSaved={() => void reload()} />
      <StockEntryModal open={Boolean(stockProduct)} onClose={() => setStockProduct(null)} product={stockProduct} onSaved={() => void reload()} />
      <ConflictResolutionModal open={Boolean(selectedConflictBarcode)} onClose={() => setSelectedConflictBarcode(null)} barcode={selectedConflictBarcode} onResolved={() => { loadConflicts(); void reload(); }} />
      <LabelsModal open={labelsModalOpen} onClose={() => setLabelsModalOpen(false)} products={allProducts} onReloadRequested={reload} />
    </div>
  );
}
