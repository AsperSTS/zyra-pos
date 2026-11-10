import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Camera, Minus, Plus, Search, ShoppingCart, Trash2 } from "lucide-react";
import { AppError, api, type QuoteCartResponse, type QuoteLineResult } from "../../api";
import { OpenCashModal } from "../cash/OpenCashModal";
import type { Customer, Product, SaleDetail } from "../../bindings";
import { money, qty } from "../../lib/format";
import { BarcodeScannerHandler } from "../../lib/scanner";
import { Receipt } from "../receipt";
import { Scanner } from "../../components/LazyScanner";
import { Button, Card, Empty, Input, useToast } from "../../components/ui";
import { CartTabs, type CartSlotSummary } from "./CartTabs";
import { ConflictModal } from "./ConflictModal";
import { MixedPaymentModal } from "./MixedPaymentModal";

export interface CartItem {
  product: Product;
  qtyMilli: number;
}

/**
 * Cambia la copia guardada de cada producto por la vigente y quita los dados de baja.
 * El catálogo del arranque es parcial (500 productos): si no viene, se deja como está y
 * el núcleo valida precio y estado al cobrar (R12, R19).
 */
export function refreshCarts(
  prev: Record<number, CartItem[]>,
  byId: Map<string, Product>,
): Record<number, CartItem[]> {
  let changed = false;
  const next: Record<number, CartItem[]> = {};
  for (const [slot, items] of Object.entries(prev)) {
    next[Number(slot)] = items.flatMap((item) => {
      const fresh = byId.get(item.product.id);
      if (!fresh) return [item];
      if (!fresh.active) {
        changed = true;
        return [];
      }
      if (fresh !== item.product) changed = true;
      return [{ ...item, product: fresh }];
    });
  }
  return changed ? next : prev;
}

export function SellScreen({
  products,
  customers,
  reload,
  ticket,
}: {
  products: Product[];
  customers: Customer[];
  reload: () => Promise<void>;
  ticket?: { businessName: string; footer: string };
}) {
  const notify = useToast();
  const [activeSlot, setActiveSlot] = useState(1);
  const [carts, setCarts] = useState<Record<number, CartItem[]>>({ 1: [], 2: [], 3: [], 4: [] });
  const [quotes, setQuotes] = useState<Record<number, QuoteCartResponse | null>>({ 1: null, 2: null, 3: null, 4: null });
  const [query, setQuery] = useState("");
  const [searchResults, setSearchResults] = useState<Product[]>([]);
  const [conflictData, setConflictData] = useState<{ code: string; matches: Product[] } | null>(null);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [scannerOpen, setScannerOpen] = useState(false);
  const [receipt, setReceipt] = useState<SaleDetail | null>(null);
  const [openCash, setOpenCash] = useState(false);
  const [quoting, setQuoting] = useState(false);
  const [quoteError, setQuoteError] = useState("");
  const loadedSlotsRef = useRef(false);
  const modalOpen = paymentOpen || scannerOpen || openCash || Boolean(receipt) || Boolean(conflictData);

  const cart = carts[activeSlot] ?? [];
  const activeQuote = quotes[activeSlot] ?? null;

  // R27: Cargar los 4 carritos pendientes persistidos en SQLite al montar
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const entries = await Promise.all(
          [1, 2, 3, 4].map(async (slot) => {
            const saved = await api.getPendingCart(slot - 1);
            const parsed: unknown = saved?.cart ?? [];
            const rawItems = Array.isArray(parsed) ? (parsed as CartItem[]) : [];
            return [slot, rawItems] as const;
          }),
        );
        if (cancelled) return;
        const nextCarts: Record<number, CartItem[]> = { 1: [], 2: [], 3: [], 4: [] };
        for (const [slot, items] of entries) {
          nextCarts[slot] = items.filter(
            (i) => i && typeof i.qtyMilli === "number" && i.qtyMilli > 0 && i.product?.id,
          );
        }
        loadedSlotsRef.current = true;
        setCarts(nextCarts);
      } catch {
        loadedSlotsRef.current = true;
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // Los carritos guardados llevan una copia del producto: al recargar el catálogo se usa la
  // versión vigente (precio, nombre, unidad) y se quitan los productos dados de baja (R12).
  useEffect(() => {
    if (!loadedSlotsRef.current) return;
    const byId = new Map(products.map((p) => [p.id, p]));
    setCarts((prev) => refreshCarts(prev, byId));
  }, [products]);

  // R3, R21, R22, R27, R71: Cotizar carrito en Rust (`api.quoteCart`) y persistir ranura (`api.savePendingCart`)
  useEffect(() => {
    if (!loadedSlotsRef.current) return;
    let cancelled = false;
    const currentItems = carts[activeSlot] ?? [];
    void api
      .savePendingCart(activeSlot - 1, `Carrito ${activeSlot}`, JSON.stringify(currentItems))
      .catch(() => undefined);

    if (currentItems.length === 0) {
      setQuotes((prev) => ({ ...prev, [activeSlot]: null }));
      setQuoting(false);
      setQuoteError("");
      return;
    }

    setQuoting(true);
    void (async () => {
      try {
        const res = await api.quoteCart({
          items: currentItems.map((i) => ({
            productId: i.product.id,
            code: i.product.barcode,
            name: i.product.name,
            qtyMilli: i.qtyMilli,
            unit: i.product.unit,
          })),
        });
        if (!cancelled) {
          setQuotes((prev) => ({ ...prev, [activeSlot]: res }));
          setQuoteError("");
          setQuoting(false);
        }
      } catch (reason) {
        if (!cancelled) {
          setQuotes((prev) => ({ ...prev, [activeSlot]: null }));
          setQuoteError(String(reason));
          setQuoting(false);
        }
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [activeSlot, carts]);

  const subtotalCents = activeQuote?.totalCents ?? 0;
  // Solo se cobra con una cotización vigente del núcleo: nunca con un total viejo o en cero.
  const canCharge = cart.length > 0 && !quoting && activeQuote !== null;

  const lineQuoteByProductId = useMemo(() => {
    const map = new Map<string, QuoteLineResult>();
    for (const line of activeQuote?.lines ?? []) {
      if (line.productId) {
        map.set(line.productId, line);
      }
    }
    return map;
  }, [activeQuote]);

  const slotSummaries: CartSlotSummary[] = useMemo(() => {
    return [1, 2, 3, 4].map((slot) => {
      const items = carts[slot] ?? [];
      const q = quotes[slot];
      return { slot, itemCount: items.length, totalCents: q?.totalCents ?? 0 };
    });
  }, [carts, quotes]);

  const addProduct = useCallback(
    (product: Product, deltaMilli = 1000) => {
      setCarts((prev) => {
        const current = prev[activeSlot] ?? [];
        const existingIdx = current.findIndex((i) => i.product.id === product.id);
        if (existingIdx >= 0) {
          const updated = [...current];
          const existing = updated[existingIdx]!;
          updated[existingIdx] = { ...existing, qtyMilli: existing.qtyMilli + deltaMilli };
          return { ...prev, [activeSlot]: updated };
        }
        return { ...prev, [activeSlot]: [...current, { product, qtyMilli: deltaMilli }] };
      });
      notify(`Agregado: ${product.name}`);
    },
    [activeSlot, notify],
  );

  const handleScanCode = useCallback(
    async (code: string, fallback?: Product) => {
      setQuery("");
      setSearchResults([]);
      try {
        const matches = await api.matchesByCode(code);
        if (matches.length === 0 && fallback) {
          addProduct(fallback);
        } else if (matches.length === 0) {
          notify(`Sin producto para: ${code}`, "error");
        } else if (matches.length === 1 && matches[0]) {
          addProduct(matches[0]);
        } else {
          setConflictData({ code, matches });
        }
      } catch {
        notify("Error al buscar código", "error");
      }
    },
    [addProduct, notify],
  );

  // Enter en el buscador: primero el código exacto (barras o interno); si no hay, el primer resultado.
  const submitSearch = async () => {
    const text = query.trim();
    if (!text) return;
    await handleScanCode(text, searchResults[0]);
  };

  // Lector de códigos de barras por teclado (T3.6)
  useEffect(() => {
    const handler = new BarcodeScannerHandler({
      onScan: (code) => void handleScanCode(code),
      onSearchSuggest: (text) => setQuery(text),
    });
    const onKeyDown = (e: KeyboardEvent) => {
      // Con una ventana abierta (cobro, recibo, cámara) los atajos y el lector no tocan el carrito:
      // cambiar de ranura a mitad del cobro registraría otro carrito.
      if (modalOpen) return;
      // Atajos de Zyra: F1 a F4 cambian ranura de carrito; F5 abre cobro
      if (e.key === "F1") { e.preventDefault(); setActiveSlot(1); }
      else if (e.key === "F2") { e.preventDefault(); setActiveSlot(2); }
      else if (e.key === "F3") { e.preventDefault(); setActiveSlot(3); }
      else if (e.key === "F4") { e.preventDefault(); setActiveSlot(4); }
      else if (e.key === "F5") {
        e.preventDefault();
        if (canCharge) setPaymentOpen(true);
      } else {
        handler.handleKeyDown(e);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleScanCode, canCharge, modalOpen]);

  // Búsqueda de productos en catálogo
  useEffect(() => {
    const text = query.trim();
    if (text.length < 2) {
      setSearchResults([]);
      return;
    }
    const t = setTimeout(async () => {
      try {
        const results = await api.listProducts(text, false, 8);
        setSearchResults(results);
      } catch {
        setSearchResults([]);
      }
    }, 120);
    return () => clearTimeout(t);
  }, [query]);

  const updateItemQty = (productId: string, newMilli: number) => {
    setCarts((prev) => {
      const current = prev[activeSlot] ?? [];
      if (newMilli <= 0) {
        return { ...prev, [activeSlot]: current.filter((i) => i.product.id !== productId) };
      }
      return {
        ...prev,
        [activeSlot]: current.map((i) => (i.product.id === productId ? { ...i, qtyMilli: newMilli } : i)),
      };
    });
  };

  const removeItem = (productId: string) => updateItemQty(productId, 0);

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Barra superior con buscador y pestañas F1-F4 */}
      <div className="border-b border-line px-4 py-2.5 md:px-6 bg-surface/40">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <CartTabs activeSlot={activeSlot} slots={slotSummaries} onSelectSlot={setActiveSlot} />
          <Button variant="secondary" size="sm" onClick={() => setScannerOpen(true)}>
            <Camera size={14} /> Cámara
          </Button>
        </div>

        <div className="relative mt-2">
          <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              // El lector también teclea aquí: este Enter se atiende una sola vez.
              e.preventDefault();
              e.stopPropagation();
              void submitSearch();
            }}
            autoComplete="off"
            autoCorrect="off"
            spellCheck={false}
            placeholder="Escanear o buscar por nombre o código…"
            className="pl-9 h-10"
          />
          {searchResults.length > 0 && (
            <div className="absolute inset-x-0 top-full z-20 mt-1 max-h-60 overflow-y-auto rounded-xl border border-line bg-surface p-1 shadow-2xl">
              {searchResults.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => {
                    addProduct(p);
                    setQuery("");
                    setSearchResults([]);
                  }}
                  className="flex w-full items-center justify-between rounded-lg p-2 text-left text-xs hover:bg-card"
                >
                  <span className="font-semibold text-paper truncate">{p.name}</span>
                  <span className="font-mono text-lime tabular-nums">{money(p.price_cents)}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Lista del carrito (adaptada para 1366×768 sin scroll vertical de la ventana) */}
      <div className="flex-1 overflow-y-auto px-4 py-3 md:px-6 space-y-2">
        {cart.length === 0 ? (
          <Empty icon={<ShoppingCart size={20} />} title="Carrito vacío" hint="Escanea o busca productos para iniciar la venta." />
        ) : (
          cart.map(({ product, qtyMilli }) => {
            const isContinuous = product.unit !== "PIEZA" && product.unit !== "PZA";
            const step = isContinuous ? 500 : 1000;
            const quotedLine = lineQuoteByProductId.get(product.id);
            const lineTotal = quotedLine?.netCents ?? quotedLine?.subtotalCents ?? product.price_cents;
            return (
              <Card key={product.id} className="p-3">
                <div className="flex items-center justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-semibold text-paper truncate">{product.name}</div>
                    <div className="flex flex-wrap items-center gap-2 text-xs text-muted tabular-nums">
                      <span>{money(quotedLine?.unitPriceCents ?? product.price_cents)} /{product.unit}</span>
                      {quotedLine?.promoName && (
                        <span className="rounded bg-lime/15 px-1.5 py-0.5 text-[10px] font-bold text-lime">
                          {quotedLine.promoName} (-{money(quotedLine.discountCents)})
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => updateItemQty(product.id, qtyMilli - step)}
                      className="grid h-8 w-8 place-items-center rounded-lg border border-line bg-surface text-paper hover:bg-line-soft"
                    >
                      <Minus size={14} />
                    </button>
                    <span className="min-w-12 text-center text-xs font-bold tabular-nums">
                      {qty(qtyMilli)} {product.unit}
                    </span>
                    <button
                      type="button"
                      onClick={() => updateItemQty(product.id, qtyMilli + step)}
                      className="grid h-8 w-8 place-items-center rounded-lg border border-line bg-surface text-paper hover:bg-line-soft"
                    >
                      <Plus size={14} />
                    </button>
                  </div>
                  <div className="text-right min-w-20">
                    <div className="text-sm font-bold text-paper tabular-nums">{money(lineTotal)}</div>
                  </div>
                  <button
                    type="button"
                    onClick={() => removeItem(product.id)}
                    className="grid h-8 w-8 place-items-center rounded-lg text-muted hover:text-danger"
                  >
                    <Trash2 size={15} />
                  </button>
                </div>
              </Card>
            );
          })
        )}
      </div>

      {/* Tarjeta carbón única para el total con botón Lima de cobro (DESIGN.md) */}
      <div className="border-t border-line bg-surface p-4 md:px-6">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-[11px] uppercase tracking-wider text-muted font-semibold">Total venta</div>
            <div className="text-3xl font-extrabold tracking-tight text-paper tabular-nums">
              {quoting && !activeQuote ? "…" : money(subtotalCents)}
            </div>
            {quoteError && cart.length > 0 && (
              <div className="mt-1 max-w-md text-xs text-danger">No se pudo calcular el total: {quoteError}</div>
            )}
          </div>
          <Button
            size="lg"
            onClick={() => setPaymentOpen(true)}
            disabled={!canCharge}
            className="h-14 px-8 text-base font-bold min-w-48"
          >
            Cobrar (F5)
          </Button>
        </div>
      </div>

      {/* Modales */}
      {conflictData && (
        <ConflictModal
          open={Boolean(conflictData)}
          code={conflictData.code}
          matches={conflictData.matches}
          onSelect={(p) => addProduct(p)}
          onClose={() => setConflictData(null)}
        />
      )}

      {paymentOpen && (
        <MixedPaymentModal
          open={paymentOpen}
          totalCents={subtotalCents}
          customers={customers}
          onClose={() => setPaymentOpen(false)}
          onConfirm={async (data) => {
            let sale;
            try {
              sale = await api.createSale({
                // Precio de lista vigente según la cotización del núcleo (R19): un carrito
                // guardado no manda un precio viejo que exigiría permiso de cambio de precio.
                items: cart.map((i) => ({
                  productId: i.product.id,
                  qtyMilli: i.qtyMilli,
                  unitPriceCents: lineQuoteByProductId.get(i.product.id)?.unitPriceCents ?? i.product.price_cents,
                })),
                paymentMethod: data.payments[0]?.method ?? "efectivo",
                paidCents: data.paidCents,
                payments: data.payments,
                customerId: data.customerId,
                note: data.note,
              });
            } catch (reason) {
              // Caja cerrada y la tienda exige abrirla: se abre aquí mismo y se vuelve al cobro.
              if (reason instanceof AppError && reason.code === "cash_closed") {
                setPaymentOpen(false);
                setOpenCash(true);
                return;
              }
              throw reason;
            }
            // La venta ya quedó registrada: desde aquí ningún error debe invitar a cobrar de nuevo.
            setCarts((prev) => ({ ...prev, [activeSlot]: [] }));
            setPaymentOpen(false);
            void reload();
            if (sale.id) {
              try {
                const detail = await api.getSale(sale.id);
                if (detail) setReceipt(detail);
              } catch {
                notify("Venta registrada. No se pudo mostrar el ticket.", "error");
              }
            }
          }}
        />
      )}

      <OpenCashModal
        open={openCash}
        onClose={() => setOpenCash(false)}
        onSaved={() => {
          notify("Caja abierta. Ya puede cobrar.");
          void reload();
          setPaymentOpen(true);
        }}
      />
      <Scanner open={scannerOpen} onClose={() => setScannerOpen(false)} onScan={handleScanCode} />
      <Receipt
        open={Boolean(receipt)}
        sale={receipt}
        customers={customers}
        onClose={() => setReceipt(null)}
        onNewSale={() => setReceipt(null)}
        businessName={ticket?.businessName}
        footer={ticket?.footer}
      />
    </div>
  );
}
