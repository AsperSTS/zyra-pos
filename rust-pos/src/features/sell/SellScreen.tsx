import { useCallback, useEffect, useRef, useState } from "react";
import { Camera, Percent, Search, ShoppingCart } from "lucide-react";
import { AppError, api } from "../../api";
import { OpenCashModal } from "../cash/OpenCashModal";
import type { Customer, Product, SaleDetail } from "../../bindings";
import { money, qty } from "../../lib/format";
import { usePhone } from "../../lib/usePhone";
import { BarcodeScannerHandler } from "../../lib/scanner";
import { Receipt } from "../receipt";
import { Scanner } from "../../components/LazyScanner";
import { Button, Empty, Input, cn, useToast } from "../../components/ui";
import { CartDiscountModal, ItemAdjustModal, discountText } from "./AdjustModals";
import { CartLine } from "./CartLine";
import { CartTabs } from "./CartTabs";
import { ConflictModal } from "./ConflictModal";
import { CustomerSelect } from "./CustomerSelect";
import { MixedPaymentModal } from "./MixedPaymentModal";
import { useCarts, type CartItem } from "./useCarts";

export { refreshCarts, type CartItem } from "./useCarts";

/** ¿La tecla se escribió dentro de un campo de texto, lista o área editable? */
function isEditable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

export function SellScreen({
  products,
  customers,
  reload,
  ticket,
  canChangePrice = false,
}: {
  products: Product[];
  customers: Customer[];
  reload: () => Promise<void>;
  ticket?: { businessName: string; footer: string };
  /** Permiso `cambiar_precio` del usuario: sin él el renglón solo admite descuento. */
  canChangePrice?: boolean;
}) {
  const notify = useToast();
  const carts = useCarts(products);
  const { activeSlot, setActiveSlot, cart, canCharge, lineQuoteByProductId, addToCart } = carts;
  // Sin los carritos guardados no se guarda encima: se avisa una vez para que no se crea que se perdieron.
  useEffect(() => {
    if (carts.loadFailed) {
      notify("No se pudieron recuperar los carritos guardados. Los de esta sesión no se guardarán hasta reiniciar; los anteriores no se tocan.", "error");
    }
  }, [carts.loadFailed, notify]);
  // Los atajos de teclado solo se anuncian donde hay teclado.
  const phone = usePhone();
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const [searchResults, setSearchResults] = useState<Product[]>([]);
  // Resultado resaltado: Enter agrega ese; las flechas lo mueven.
  const [highlight, setHighlight] = useState(0);
  const [conflictData, setConflictData] = useState<{ code: string; matches: Product[] } | null>(null);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [scannerOpen, setScannerOpen] = useState(false);
  const [receipt, setReceipt] = useState<SaleDetail | null>(null);
  const [openCash, setOpenCash] = useState(false);
  const [adjusting, setAdjusting] = useState<CartItem | null>(null);
  const [discountOpen, setDiscountOpen] = useState(false);
  const modalOpen = paymentOpen || scannerOpen || openCash || discountOpen || Boolean(adjusting) || Boolean(receipt) || Boolean(conflictData);

  const addProduct = useCallback(
    (product: Product) => {
      addToCart(product);
      notify(`Agregado: ${product.name}`);
    },
    [addToCart, notify],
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
      } catch (err) {
        notify(`No se pudo buscar el código: ${String(err)}`, "error");
      }
    },
    [addProduct, notify],
  );

  // Enter en el buscador: primero el código exacto (barras o interno); si no hay, el primer resultado.
  const submitSearch = async () => {
    const text = query.trim();
    if (text) await handleScanCode(text, searchResults[highlight] ?? searchResults[0]);
  };

  // Lector de códigos de barras por teclado (T3.6) y atajos: F1–F4 cambian de carrito, F5 cobra.
  useEffect(() => {
    const handler = new BarcodeScannerHandler({
      onScan: (code) => void handleScanCode(code),
      // Se tecleó sin ningún campo enfocado: lo escrito pasa al buscador y ahí se sigue.
      onSearchSuggest: (text) => {
        setQuery(text);
        searchRef.current?.focus();
      },
    });
    const onKeyDown = (e: KeyboardEvent) => {
      // Con una ventana abierta (cobro, recibo, cámara) los atajos y el lector no tocan el carrito:
      // cambiar de ranura a mitad del cobro registraría otro carrito.
      if (modalOpen) return;
      const slot = ["F1", "F2", "F3", "F4"].indexOf(e.key) + 1;
      if (slot > 0) {
        e.preventDefault();
        setActiveSlot(slot);
      } else if (e.key === "F5") {
        e.preventDefault();
        if (canCharge) setPaymentOpen(true);
      } else if (!isEditable(e.target)) {
        // Lo que se teclea dentro de un campo es de ese campo. Antes este detector también lo
        // recibía y, tras una pausa, cambiaba el texto del buscador por la última ráfaga.
        handler.handleKeyDown(e);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleScanCode, canCharge, modalOpen, setActiveSlot]);

  // Búsqueda de productos en catálogo
  useEffect(() => {
    const text = query.trim();
    if (text.length < 2) {
      setSearchResults([]);
      return;
    }
    const t = setTimeout(async () => {
      try {
        setSearchResults(await api.listProducts(text, false, 8));
        setHighlight(0);
      } catch {
        setSearchResults([]);
      }
    }, 120);
    return () => clearTimeout(t);
  }, [query]);

  const charge = async (data: {
    payments: { method: string; amountCents: number; reference?: string | null }[];
    paidCents: number;
    customerId: string | null;
    note: string;
  }) => {
    let sale;
    try {
      sale = await api.createSale({
        // Precio de lista vigente según la cotización del núcleo (R19): un carrito guardado no
        // manda un precio viejo que exigiría permiso de cambio de precio.
        items: cart.map((i) => {
          const line = lineQuoteByProductId.get(i.product.id);
          return {
            productId: i.product.id,
            qtyMilli: i.qtyMilli,
            unitPriceCents: line?.unitPriceCents ?? i.product.price_cents,
            // El descuento manual viaja con el importe que cotizó el núcleo (R21).
            ...(i.discount && line ? { discountCents: line.discountCents } : {}),
            ...(i.priceCents !== undefined ? { priceOverrideReason: i.priceReason ?? "" } : {}),
          };
        }),
        discountCents: carts.activeQuote?.cartDiscountCents ?? 0,
        paymentMethod: data.payments[0]?.method ?? "efectivo",
        paidCents: data.paidCents,
        payments: data.payments,
        // El cliente del carrito va siempre: con él el núcleo aplica su precio especial (R71).
        customerId: data.customerId ?? carts.customerId,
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
    carts.clearActive();
    setPaymentOpen(false);
    void reload();
    if (!sale.id) return;
    try {
      const detail = await api.getSale(sale.id);
      if (detail) setReceipt(detail);
    } catch {
      notify("Venta registrada. No se pudo mostrar el ticket.", "error");
    }
  };

  const totalText = carts.quoting && !carts.activeQuote ? "…" : money(carts.totalCents);
  const customerSelect = (
    <CustomerSelect
      customers={customers}
      value={carts.customerId}
      onChange={(id) => carts.setCustomer(id)}
      phone={phone}
    />
  );

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Barra superior: en escritorio lleva pestañas F1-F4 y buscador; en teléfono solo el buscador. */}
      <div className="border-b border-line bg-surface/40 px-4 py-2.5 md:px-6">
        {!phone && (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <CartTabs activeSlot={activeSlot} slots={carts.slotSummaries} onSelectSlot={setActiveSlot} />
          </div>
        )}

        <div className={cn("relative", !phone && "mt-2")}>
          <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
          <Input
            ref={searchRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (searchResults.length > 0 && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
                e.preventDefault();
                setHighlight((i) => Math.min(searchResults.length - 1, Math.max(0, i + (e.key === "ArrowDown" ? 1 : -1))));
                return;
              }
              if (e.key === "Escape" && (searchResults.length > 0 || query)) {
                e.stopPropagation();
                setQuery("");
                setSearchResults([]);
                return;
              }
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
            aria-label="Buscar producto"
            className="h-10 pl-9"
          />
          {searchResults.length > 0 && (
            <div className="absolute inset-x-0 top-full z-20 mt-1 max-h-60 overflow-y-auto rounded-xl border border-line bg-surface p-1 shadow-2xl">
              {searchResults.map((p, index) => (
                <button
                  key={p.id}
                  type="button"
                  aria-current={index === highlight}
                  onPointerEnter={() => setHighlight(index)}
                  onClick={() => {
                    addProduct(p);
                    setQuery("");
                    setSearchResults([]);
                  }}
                  className={cn("flex w-full items-center justify-between gap-3 rounded-lg p-2 text-left text-[13px]", index === highlight && "bg-card ring-1 ring-lime/40")}
                >
                  <span className="min-w-0">
                    <span className="block truncate font-semibold text-paper">{p.name}</span>
                    <span className={cn("block truncate text-xs", p.stock_milli <= 0 ? "text-danger" : "text-muted")}>
                      {p.barcode || p.internal_code || "sin código"} · {qty(p.stock_milli)} {p.unit} en existencia
                    </span>
                  </span>
                  <span className="shrink-0 font-semibold tabular-nums text-paper">{money(p.price_cents)}</span>
                </button>
              ))}
              {!phone && <div className="px-2 pb-1 pt-1.5 text-xs text-muted">Flechas para moverse · Enter agrega el resaltado · Esc cierra</div>}
            </div>
          )}
        </div>
      </div>

      <div className="flex min-h-0 flex-1 md:grid md:grid-cols-[minmax(0,1fr)_22rem]">
        {/* Lista del carrito: en escritorio es una tabla (producto, cantidad, importe). */}
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          {!phone && cart.length > 0 && (
            <div className="grid grid-cols-[minmax(0,1fr)_11rem_6rem_2rem] gap-3 border-b border-line px-[calc(1.5rem+13px)] py-2 text-xs font-semibold text-muted">
              <span>Producto</span>
              <span className="text-center">Cantidad</span>
              <span className="text-right">Importe</span>
              <span />
            </div>
          )}
          <div className="flex-1 space-y-2 overflow-y-auto px-4 py-3 md:px-6">
            {cart.length === 0 ? (
              <Empty icon={<ShoppingCart size={20} />} title="Carrito vacío" hint="Escanee o busque productos para iniciar la venta." />
            ) : (
              cart.map((item) => (
                <CartLine
                  key={item.product.id}
                  item={item}
                  quote={lineQuoteByProductId.get(item.product.id)}
                  onQty={(milli) => carts.setQty(item.product.id, milli)}
                  onRemove={() => carts.removeItem(item.product.id)}
                  onAdjust={() => setAdjusting(item)}
                />
              ))
            )}
            {phone && cart.length > 0 && (
              <button
                type="button"
                onClick={() => setDiscountOpen(true)}
                className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl border border-dashed border-line text-[13px] font-semibold text-muted hover:text-paper"
              >
                <Percent size={16} aria-hidden="true" />
                {carts.cartDiscount ? `Descuento a la venta: ${discountText(carts.cartDiscount)}` : "Descuento a la venta"}
              </button>
            )}
          </div>
        </div>

        {/* Escritorio: cliente y resumen arriba; total y cobro anclados abajo sin huecos muertos. */}
        {!phone && (
          <aside className="flex min-h-0 flex-col overflow-y-auto border-l border-line bg-surface p-6" aria-label="Resumen de la venta">
            <div className="space-y-4">
              <div>
                <div className="mb-1.5 text-xs font-semibold uppercase tracking-wider text-muted">
                  Cliente
                </div>
                {customerSelect}
              </div>

              <div className="rounded-xl border border-line bg-ink/40 p-4">
                <dl className="space-y-2 text-sm">
                  <div className="flex items-center justify-between">
                    <dt className="text-muted">Productos</dt>
                    <dd className="font-semibold tabular-nums text-paper">{cart.length}</dd>
                  </div>
                  <div className="flex items-center justify-between">
                    <dt className="text-muted">Piezas</dt>
                    <dd className="font-semibold tabular-nums text-paper">
                      {qty(cart.reduce((sum, i) => sum + i.qtyMilli, 0))}
                    </dd>
                  </div>
                  {cart.length > 0 && carts.activeQuote && carts.activeQuote.totalDiscountCents > 0 && (
                    <div className="space-y-1.5 border-t border-line pt-2.5">
                      <div className="flex items-center justify-between">
                        <dt className="text-muted">Subtotal</dt>
                        <dd className="font-medium tabular-nums text-paper">
                          {money(carts.activeQuote.grossCents)}
                        </dd>
                      </div>
                      <div className="flex items-center justify-between text-good">
                        <dt>Descuentos</dt>
                        <dd className="font-semibold tabular-nums">
                          −{money(carts.activeQuote.totalDiscountCents)}
                        </dd>
                      </div>
                    </div>
                  )}
                </dl>
                {cart.length > 0 && (
                  <Button
                    variant="secondary"
                    size="sm"
                    className="mt-3 h-9 w-full"
                    onClick={() => setDiscountOpen(true)}
                  >
                    <Percent size={14} />
                    {carts.cartDiscount
                      ? `Descuento a la venta: ${discountText(carts.cartDiscount)}`
                      : "Descuento a la venta"}
                  </Button>
                )}
              </div>
            </div>

            <div className="mt-auto space-y-4 border-t border-line pt-5">
              <div role="group" aria-label="Total a cobrar">
                <div className="text-xs font-semibold uppercase tracking-wider text-muted">
                  Total a cobrar
                </div>
                <div className="mt-1.5 text-4xl font-bold leading-none tracking-tight tabular-nums text-paper">
                  {totalText}
                </div>
                {carts.quoteError && cart.length > 0 && (
                  <div className="mt-2 text-xs text-danger">
                    No se pudo calcular el total: {carts.quoteError}
                  </div>
                )}
              </div>

              <div className="space-y-2.5">
                <Button
                  size="lg"
                  aria-label="Cobrar (F5)"
                  onClick={() => setPaymentOpen(true)}
                  disabled={!canCharge}
                  className="h-14 w-full rounded-xl px-5 text-base font-bold"
                >
                  <span className="flex w-full items-center justify-between">
                    <span>Cobrar</span>
                    <kbd className="rounded-md border border-ink/25 bg-ink/15 px-2 py-0.5 font-mono text-xs font-semibold">
                      F5
                    </kbd>
                  </span>
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => setScannerOpen(true)}
                  className="h-11 w-full rounded-xl"
                >
                  <Camera size={16} /> Escanear con la cámara
                </Button>
              </div>

              <div className="flex items-center justify-between border-t border-line-soft pt-3 text-xs text-muted">
                <span>
                  <kbd className="font-mono font-semibold text-paper">F1–F4</kbd> Carritos
                </span>
                <span>
                  <kbd className="font-mono font-semibold text-paper">F5</kbd> Cobrar
                </span>
                <span>
                  <kbd className="font-mono font-semibold text-paper">Esc</kbd> Limpiar
                </span>
              </div>
            </div>
          </aside>
        )}
      </div>

      {/* Teléfono: carritos, cliente, total y cobro abajo, al alcance del pulgar derecho. */}
      {phone && (
        <div
          role="region"
          aria-label="Controles de venta móvil"
          className="space-y-2.5 border-t border-line bg-surface px-4 py-3"
        >
          <CartTabs activeSlot={activeSlot} slots={carts.slotSummaries} onSelectSlot={setActiveSlot} compact />
          {customerSelect}
          <div className="flex items-center justify-between gap-4 pt-0.5">
            <div role="group" aria-label="Total a cobrar">
              <div className="text-xs font-semibold uppercase tracking-wider text-muted">Total a cobrar</div>
              <div className="text-3xl font-extrabold tracking-tight tabular-nums text-paper">{totalText}</div>
              {carts.quoteError && cart.length > 0 && (
                <div className="mt-1 max-w-md text-xs text-danger">No se pudo calcular el total: {carts.quoteError}</div>
              )}
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => setScannerOpen(true)}
                aria-label="Escanear con la cámara"
                className="grid h-14 w-14 shrink-0 place-items-center rounded-xl border border-line bg-card text-paper"
              >
                <Camera size={24} />
              </button>
              <Button size="lg" onClick={() => setPaymentOpen(true)} disabled={!canCharge} className="h-14 min-w-36 px-6 text-base font-bold">
                Cobrar
              </Button>
            </div>
          </div>
        </div>
      )}

      {adjusting && (
        <ItemAdjustModal
          item={cart.find((i) => i.product.id === adjusting.product.id) ?? adjusting}
          canChangePrice={canChangePrice}
          onApply={(change) => carts.adjustItem(adjusting.product.id, change)}
          onClose={() => setAdjusting(null)}
        />
      )}
      {discountOpen && (
        <CartDiscountModal
          discount={carts.cartDiscount}
          subtotalCents={(carts.activeQuote?.subtotalCents ?? carts.activeQuote?.grossCents ?? 0)}
          onApply={carts.setCartDiscount}
          onClose={() => setDiscountOpen(false)}
        />
      )}

      {conflictData && (
        <ConflictModal
          open
          code={conflictData.code}
          matches={conflictData.matches}
          onSelect={(p) => addProduct(p)}
          onClose={() => setConflictData(null)}
        />
      )}

      {paymentOpen && (
        <MixedPaymentModal
          open
          totalCents={carts.totalCents}
          customers={customers}
          cartCustomerId={carts.customerId}
          onClose={() => setPaymentOpen(false)}
          onConfirm={charge}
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
