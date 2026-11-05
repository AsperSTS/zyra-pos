import { useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  AlertTriangle,
  ArrowDownUp,
  Boxes,
  Pencil,
  Plus,
  Search,
} from "lucide-react";
import { money, qty } from "../lib/format";
import type { Product } from "../bindings";
import { useProductsInfinite } from "../hooks";
import { ProductForm } from "../components/ProductForm";
import { StockModal } from "../components/StockModal";
import {
  Badge,
  Button,
  Card,
  Empty,
  Input,
  Spinner,
  Stat,
  cn,
} from "../components/ui";

type Filter = "todos" | "bajo" | "sobregiro" | "inactivos";

export function Inventory({
  products: initialProducts,
  reload,
}: {
  products: Product[];
  reload: () => Promise<void>;
}) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("todos");
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<Product | null>(null);
  const [stockFor, setStockFor] = useState<Product | null>(null);

  const {
    data,
    fetchNextPage,
    hasNextPage,
    isFetchingNextPage,
  } = useProductsInfinite(query.trim(), filter === "inactivos", 50);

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
      if (filter === "bajo" && product.stock_milli >= product.stock_min_milli)
        return false;
      if (filter === "sobregiro" && product.stock_milli >= 0) return false;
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
    const active = allProducts.filter((product) => product.active);
    let value = 0;
    let low = 0;
    let oversold = 0;
    for (const product of active) {
      value += ((product.cost_cents ?? 0) * product.stock_milli) / 1000;
      if (product.stock_milli < product.stock_min_milli) low += 1;
      if (product.stock_milli < 0) oversold += 1;
    }
    return { value, low, oversold, count: active.length };
  }, [allProducts]);

  const filters: { id: Filter; label: string; count?: number }[] = [
    { id: "todos", label: "Todos", count: totals.count },
    { id: "bajo", label: "Bajo mínimo", count: totals.low },
    { id: "sobregiro", label: "Sobregiro", count: totals.oversold },
    { id: "inactivos", label: "Inactivos" },
  ];

  const parentRef = useRef<HTMLDivElement>(null);

  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 125,
    overscan: 5,
  });

  const virtualItems = virtualizer.getVirtualItems();

  useEffect(() => {
    const lastItem = virtualItems[virtualItems.length - 1];
    if (!lastItem) return;
    if (
      lastItem.index >= filtered.length - 1 &&
      hasNextPage &&
      !isFetchingNextPage
    ) {
      void fetchNextPage();
    }
  }, [virtualItems, filtered.length, hasNextPage, isFetchingNextPage, fetchNextPage]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Inventario</h1>
            <p className="text-xs text-muted">
              El stock se deriva de movimientos; nunca se edita a mano.
            </p>
          </div>
          <Button
            onClick={() => {
              setEditing(null);
              setFormOpen(true);
            }}
          >
            <Plus size={16} /> Nuevo producto
          </Button>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-2.5 lg:grid-cols-4">
          <Stat label="Productos activos" value={totals.count} />
          <Stat
            label="Valor a costo"
            value={money(totals.value)}
            hint="costo × stock actual"
          />
          <Stat
            label="Bajo mínimo"
            value={totals.low}
            tone={totals.low > 0 ? "warn" : undefined}
          />
          <Stat
            label="En sobregiro"
            value={totals.oversold}
            tone={totals.oversold > 0 ? "danger" : undefined}
          />
        </div>

        <div className="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center">
          <div className="relative flex-1">
            <Search
              size={16}
              className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted"
            />
            <Input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Buscar por nombre, código o categoría…"
              className="pl-9"
            />
          </div>
          <div className="no-scrollbar -mx-1 flex gap-1.5 overflow-x-auto px-1">
            {filters.map((item) => (
              <button
                key={item.id}
                onClick={() => setFilter(item.id)}
                className={cn(
                  "shrink-0 rounded-lg border px-2.5 py-2 text-[12px] font-semibold transition-colors",
                  filter === item.id
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-line bg-card text-muted hover:text-paper",
                )}
              >
                {item.label}
                {item.count !== undefined && (
                  <span className="ml-1 opacity-60">{item.count}</span>
                )}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div ref={parentRef} className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {filtered.length === 0 ? (
          <Empty
            icon={<Boxes size={20} />}
            title="Sin productos que mostrar"
            hint={
              query
                ? "Ningún producto coincide con la búsqueda."
                : "Crea el primer producto para empezar a vender."
            }
            action={
              !query ? (
                <Button
                  onClick={() => {
                    setEditing(null);
                    setFormOpen(true);
                  }}
                >
                  <Plus size={16} /> Nuevo producto
                </Button>
              ) : undefined
            }
          />
        ) : (
          <div
            style={{
              height: `${virtualizer.getTotalSize()}px`,
              width: "100%",
              position: "relative",
            }}
          >
            {virtualizer.getVirtualItems().map((virtualRow) => {
              const product = filtered[virtualRow.index];
              if (!product) return null;
              const low =
                product.stock_milli >= 0 &&
                product.stock_milli < product.stock_min_milli;
              const oversold = product.stock_milli < 0;
              return (
                <div
                  key={product.id || virtualRow.key}
                  data-index={virtualRow.index}
                  ref={virtualizer.measureElement}
                  style={{
                    position: "absolute",
                    top: 0,
                    left: 0,
                    width: "100%",
                    transform: `translateY(${virtualRow.start}px)`,
                    paddingBottom: "8px",
                  }}
                >
                  <Card className="px-3 py-3">
                    <div className="flex items-start gap-3">
                      <div className="grid h-10 w-10 shrink-0 place-items-center rounded-xl border border-line bg-ink text-[11px] font-bold text-muted">
                        {product.internal_code || "—"}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="truncate text-sm font-semibold">
                            {product.name}
                          </span>
                          {!product.active && <Badge>Inactivo</Badge>}
                          {oversold && (
                            <Badge tone="danger">
                              <AlertTriangle size={10} /> Sobregiro
                            </Badge>
                          )}
                          {low && <Badge tone="warn">Bajo mínimo</Badge>}
                        </div>
                        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted">
                          <span className="font-mono">
                            {product.barcode || "sin código"}
                          </span>
                          {product.category && <span>{product.category}</span>}
                          <span>mín. {qty(product.stock_min_milli)}</span>
                          {product.cost_cents != null && (
                            <span>costo {money(product.cost_cents)}</span>
                          )}
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-sm font-semibold tabular-nums">
                          {money(product.price_cents)}
                        </div>
                        <div
                          className={cn(
                            "text-[13px] font-semibold tabular-nums",
                            oversold
                              ? "text-danger"
                              : low
                                ? "text-warn"
                                : "text-muted",
                          )}
                        >
                          {qty(product.stock_milli)}
                        </div>
                      </div>
                    </div>

                    <div className="mt-2.5 flex items-center justify-end gap-1.5">
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => setStockFor(product)}
                      >
                        <ArrowDownUp size={14} /> Movimiento
                      </Button>
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => {
                          setEditing(product);
                          setFormOpen(true);
                        }}
                      >
                        <Pencil size={14} /> Editar
                      </Button>
                    </div>
                  </Card>
                </div>
              );
            })}
          </div>
        )}
        {isFetchingNextPage && (
          <div className="py-2 text-center text-xs text-muted">
            <Spinner /> Cargando más productos…
          </div>
        )}
      </div>

      <ProductForm
        open={formOpen}
        onClose={() => setFormOpen(false)}
        product={editing}
        onSaved={() => void reload()}
      />

      <StockModal
        open={Boolean(stockFor)}
        onClose={() => setStockFor(null)}
        product={stockFor}
        onSaved={() => void reload()}
      />
    </div>
  );
}
