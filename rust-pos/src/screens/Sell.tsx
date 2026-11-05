import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Camera,
  Minus,
  PackageSearch,
  Plus,
  Search,
  ShoppingCart,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../api";
import { money, qty, unitPrice } from "../lib/format";
import type {
  CartLine,
  Customer,
  Product,
  SaleDetail,
} from "../bindings";
import { PaymentModal } from "../components/PaymentModal";
import { Receipt } from "../components/Receipt";
import { Scanner } from "../components/Scanner";
import { Badge, Button, Empty, Input, Spinner, cn, useToast } from "../components/ui";

export function Sell({
  products,
  customers,
  reload,
}: {
  products: Product[];
  customers: Customer[];
  reload: () => Promise<void>;
}) {
  const notify = useToast();
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<Product[]>(products);
  const [searching, setSearching] = useState(false);
  const [cart, setCart] = useState<CartLine[]>([]);
  const [scannerOpen, setScannerOpen] = useState(false);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [receipt, setReceipt] = useState<SaleDetail | null>(null);
  const [barcodeHint, setBarcodeHint] = useState("");
  const [cartOpen, setCartOpen] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setResults(products);
  }, [products]);

  // Búsqueda en el núcleo (sin traer todo a memoria cada tecla).
  useEffect(() => {
    const text = query.trim();
    let active = true;
    if (text.length < 2) {
      setResults(products);
      setSearching(false);
      return;
    }
    setSearching(true);
    const timer = window.setTimeout(async () => {
      try {
        const found = await api.listProducts(text);
        if (active) setResults(found);
      } catch {
        // Si falla, se conserva la lista anterior.
      } finally {
        if (active) setSearching(false);
      }
    }, 140);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [query, products]);

  const total = useMemo(
    () =>
      cart.reduce((sum, line) => {
        const gross = unitPrice(line.product.price_cents, line.qty_milli);
        return sum + Math.max(0, gross - line.discount_cents);
      }, 0),
    [cart],
  );

  const count = useMemo(
    () => cart.reduce((sum, line) => sum + line.qty_milli, 0),
    [cart],
  );

  const addToCart = useCallback((product: Product, amountMilli = 1000) => {
    setCart((current) => {
      const existing = current.find((line) => line.product.id === product.id);
      if (existing) {
        return current.map((line) =>
          line.product.id === product.id
            ? {
                ...line,
                product,
                qty_milli: line.qty_milli + amountMilli,
              }
            : line,
        );
      }
      return [
        ...current,
        {
          key: product.id,
          product,
          qty_milli: amountMilli,
          discount_cents: 0,
        },
      ];
    });
    setBarcodeHint("");
  }, []);

  const setLine = (key: string, patch: Partial<CartLine>) => {
    setCart((current) =>
      current.map((line) => (line.key === key ? { ...line, ...patch } : line)),
    );
  };

  const removeLine = (key: string) => {
    setCart((current) => current.filter((line) => line.key !== key));
  };

  const clearCart = () => {
    setCart([]);
    setQuery("");
    setBarcodeHint("");
    searchRef.current?.focus();
  };

  // Lector USB: teclea rápido y termina con Enter.
  const submitCode = async (raw: string) => {
    const code = raw.trim();
    if (!code) return;
    try {
      const product = await api.findProduct(code);
      if (product) {
        addToCart(product);
        notify(`${product.name} agregado`);
        setQuery("");
      } else {
        setBarcodeHint(`No hay producto con el código ${code}`);
        notify(`Código ${code} no encontrado`, "error");
      }
    } catch (reason) {
      notify(String(reason), "error");
    }
  };

  const onSearchKey = async (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    const text = query.trim();
    if (!text) return;
    // Si la búsqueda ya devolvió un único resultado, ese se agrega.
    const first = results[0];
    if (results.length === 1 && first) {
      addToCart(first);
      setQuery("");
      return;
    }
    // Si el texto parece un código, se busca exacto.
    if (/^[0-9A-Za-z-]{4,}$/.test(text)) {
      await submitCode(text);
      return;
    }
    if (first) {
      addToCart(first);
      setQuery("");
    }
  };

  const checkout = async (data: {
    method: string;
    paidCents: number;
    customerId: string | null;
    note: string;
  }) => {
    const result = await api.createSale({
      items: cart.map((line) => ({
        productId: line.product.id,
        qtyMilli: line.qty_milli,
        unitPriceCents: line.product.price_cents,
        discountCents: line.discount_cents,
      })),
      paymentMethod: data.method,
      paidCents: data.paidCents,
      customerId: data.customerId,
      note: data.note,
    });
    setPaymentOpen(false);
    const detail = await api.getSale(result.id);
    if (detail) setReceipt(detail);
    setCart([]);
    setQuery("");
    setCartOpen(false);
    await reload();
    notify(`Venta ${result.folio} cobrada`);
  };

  const cartPanel = (
    <div className="flex h-full flex-col">
      <div className="flex items-center justify-between gap-3 border-b border-line px-4 py-3">
        <div className="flex items-center gap-2">
          <ShoppingCart size={16} className="text-lime" />
          <span className="text-sm font-semibold">Carrito</span>
          {cart.length > 0 && (
            <Badge tone="lime">{qty(count)} art.</Badge>
          )}
        </div>
        {cart.length > 0 && (
          <button
            onClick={clearCart}
            className="text-[11px] font-semibold uppercase tracking-wide text-muted transition-colors hover:text-danger"
          >
            Vaciar
          </button>
        )}
      </div>

      <div className="flex-1 overflow-y-auto px-3 py-3">
        {cart.length === 0 ? (
          <Empty
            icon={<ShoppingCart size={20} />}
            title="Sin artículos"
            hint="Toca un producto o escanea un código para empezar."
          />
        ) : (
          <div className="space-y-2">
            {cart.map((line) => {
              const gross = unitPrice(line.product.price_cents, line.qty_milli);
              const lineTotal = Math.max(0, gross - line.discount_cents);
              const oversold =
                line.product.stock_milli - line.qty_milli < 0 &&
                line.product.stock_milli >= 0;
              return (
                <div
                  key={line.key}
                  className="rounded-xl border border-line bg-ink p-2.5"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="truncate text-[13px] font-semibold">
                        {line.product.name}
                      </div>
                      <div className="mt-0.5 text-[11px] text-muted">
                        {money(line.product.price_cents)} · queda{" "}
                        {qty(line.product.stock_milli - line.qty_milli)}
                        {oversold && (
                          <span className="ml-1 text-warn">sobregiro</span>
                        )}
                      </div>
                    </div>
                    <button
                      onClick={() => removeLine(line.key)}
                      className="grid h-7 w-7 shrink-0 place-items-center rounded-lg text-muted transition-colors hover:bg-danger/10 hover:text-danger"
                      aria-label="Quitar"
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                  <div className="mt-2 flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1 rounded-lg border border-line bg-surface">
                      <button
                        onClick={() =>
                          line.qty_milli > 1000
                            ? setLine(line.key, {
                                qty_milli: line.qty_milli - 1000,
                              })
                            : removeLine(line.key)
                        }
                        className="grid h-8 w-8 place-items-center rounded-l-lg text-muted hover:text-paper"
                        aria-label="Menos"
                      >
                        <Minus size={14} />
                      </button>
                      <span className="w-10 text-center text-[13px] font-semibold tabular-nums">
                        {qty(line.qty_milli)}
                      </span>
                      <button
                        onClick={() =>
                          setLine(line.key, {
                            qty_milli: line.qty_milli + 1000,
                          })
                        }
                        className="grid h-8 w-8 place-items-center rounded-r-lg text-muted hover:text-paper"
                        aria-label="Más"
                      >
                        <Plus size={14} />
                      </button>
                    </div>
                    <span className="text-sm font-semibold tabular-nums">
                      {money(lineTotal)}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <div className="safe-bottom border-t border-line px-4 py-3">
        <div className="mb-2 flex items-end justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Total
          </span>
          <span className="text-2xl font-semibold tracking-tight tabular-nums">
            {money(total)}
          </span>
        </div>
        <Button
          size="lg"
          className="w-full"
          disabled={cart.length === 0}
          onClick={() => {
            if (
              cart.some(
                (line) =>
                  line.discount_cents > 0 &&
                  line.discount_cents >
                    unitPrice(line.product.price_cents, line.qty_milli),
              )
            ) {
              notify("Un descuento es mayor que el importe de la línea.", "error");
              return;
            }
            setPaymentOpen(true);
          }}
        >
          Cobrar {money(total)}
        </Button>
      </div>
    </div>
  );

  return (
    <div className="flex h-full min-h-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="border-b border-line px-4 pb-3 pt-4 md:px-6">
          <div className="flex items-center gap-2">
            <div className="relative flex-1">
              <Search
                size={16}
                className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted"
              />
              <Input
                ref={searchRef}
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onKeyDown={onSearchKey}
                placeholder="Buscar producto o escanear código…"
                className="h-12 pl-9 pr-9 text-base"
                autoFocus
              />
              {query && (
                <button
                  onClick={() => setQuery("")}
                  className="absolute right-2 top-1/2 grid h-7 w-7 -translate-y-1/2 place-items-center rounded-lg text-muted hover:bg-card hover:text-paper"
                  aria-label="Limpiar"
                >
                  <X size={14} />
                </button>
              )}
            </div>
            <Button
              variant="secondary"
              size="md"
              className="h-12 w-12 px-0"
              onClick={() => setScannerOpen(true)}
              aria-label="Escanear con cámara"
            >
              <Camera size={18} />
            </Button>
          </div>
          {barcodeHint && (
            <div className="mt-2 rounded-lg border border-warn/20 bg-warn/5 px-3 py-2 text-[11px] text-warn">
              {barcodeHint}
            </div>
          )}
        </div>

        <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
          <div className="mb-3 flex items-center justify-between">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              {query.trim().length >= 2 ? "Resultados" : "Productos"}
            </div>
            <div className="flex items-center gap-2 text-[11px] text-muted">
              {searching && <Spinner className="h-3 w-3" />}
              {results.length} en catálogo
            </div>
          </div>

          {results.length === 0 ? (
            <Empty
              icon={<PackageSearch size={20} />}
              title="Nada por aquí"
              hint={
                query
                  ? "Prueba con otro nombre o con el código de barras."
                  : "Agrega productos desde Inventario."
              }
            />
          ) : (
            <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3 xl:grid-cols-4">
              {results.map((product) => (
                <button
                  key={product.id}
                  onClick={() => addToCart(product)}
                  className="group flex flex-col rounded-xl border border-line bg-card p-3 text-left transition-all hover:border-lime/40 hover:bg-line-soft active:scale-[0.98]"
                >
                  <div className="line-clamp-2 min-h-[2.4em] text-[13px] font-semibold leading-tight">
                    {product.name}
                  </div>
                  <div className="mt-1 text-[10px] uppercase tracking-wide text-muted">
                    {product.category || product.internal_code || "—"}
                  </div>
                  <div className="mt-auto flex items-end justify-between pt-2">
                    <span className="text-base font-semibold tracking-tight">
                      {money(product.price_cents)}
                    </span>
                    <span
                      className={cn(
                        "text-[11px] tabular-nums",
                        product.stock_milli <= 0
                          ? "text-danger"
                          : product.stock_milli < product.stock_min_milli
                            ? "text-warn"
                            : "text-muted",
                      )}
                    >
                      {qty(product.stock_milli)}
                    </span>
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Barra de carrito en móvil */}
        {cart.length > 0 && (
          <div className="safe-bottom border-t border-line bg-surface px-4 py-3 md:hidden">
            <Button
              size="lg"
              className="w-full"
              onClick={() => setCartOpen(true)}
            >
              <ShoppingCart size={18} />
              {cart.length} · {money(total)}
            </Button>
          </div>
        )}
      </div>

      {/* Carrito de escritorio */}
      <aside className="hidden w-[340px] shrink-0 border-l border-line bg-surface md:flex md:flex-col xl:w-[380px]">
        {cartPanel}
      </aside>

      {/* Carrito de móvil */}
      {cartOpen && (
        <div className="fixed inset-0 z-40 flex flex-col bg-ink md:hidden">
          <div className="flex items-center justify-between border-b border-line px-4 py-3">
            <span className="text-sm font-semibold">Carrito</span>
            <button
              onClick={() => setCartOpen(false)}
              className="grid h-9 w-9 place-items-center rounded-full text-muted hover:bg-card hover:text-paper"
              aria-label="Cerrar carrito"
            >
              <X size={18} />
            </button>
          </div>
          <div className="min-h-0 flex-1">{cartPanel}</div>
        </div>
      )}

      <Scanner
        open={scannerOpen}
        onClose={() => setScannerOpen(false)}
        onScan={(code) => void submitCode(code)}
      />

      <PaymentModal
        open={paymentOpen}
        onClose={() => setPaymentOpen(false)}
        totalCents={total}
        customers={customers}
        onConfirm={checkout}
      />

      <Receipt
        open={Boolean(receipt)}
        sale={receipt}
        customers={customers}
        onClose={() => setReceipt(null)}
        onNewSale={() => searchRef.current?.focus()}
      />
    </div>
  );
}
