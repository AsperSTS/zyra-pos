import { useCallback, useEffect, useRef, useState } from "react";
import { Camera, Search, ShoppingCart, User } from "lucide-react";
import { AppError, api } from "../../api";
import { OpenCashModal } from "../cash/OpenCashModal";
import type { Customer, Product, SaleDetail } from "../../bindings";
import { money, qty } from "../../lib/format";
import { usePhone } from "../../lib/usePhone";
import { BarcodeScannerHandler } from "../../lib/scanner";
import { Receipt } from "../receipt";
import { Scanner } from "../../components/LazyScanner";
import { Button, Empty, Input, Select, cn, useToast } from "../../components/ui";
import { CartLine } from "./CartLine";
import { CartTabs } from "./CartTabs";
import { ConflictModal } from "./ConflictModal";
import { MixedPaymentModal } from "./MixedPaymentModal";
import { useCarts } from "./useCarts";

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
}: {
  products: Product[];
  customers: Customer[];
  reload: () => Promise<void>;
  ticket?: { businessName: string; footer: string };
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
  const [conflictData, setConflictData] = useState<{ code: string; matches: Product[] } | null>(null);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [scannerOpen, setScannerOpen] = useState(false);
  const [receipt, setReceipt] = useState<SaleDetail | null>(null);
  const [openCash, setOpenCash] = useState(false);
  const modalOpen = paymentOpen || scannerOpen || openCash || Boolean(receipt) || Boolean(conflictData);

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
    if (text) await handleScanCode(text, searchResults[0]);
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
        items: cart.map((i) => ({
          productId: i.product.id,
          qtyMilli: i.qtyMilli,
          unitPriceCents: lineQuoteByProductId.get(i.product.id)?.unitPriceCents ?? i.product.price_cents,
        })),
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

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Barra superior con buscador y pestañas F1-F4 */}
      <div className="border-b border-line bg-surface/40 px-4 py-2.5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <CartTabs activeSlot={activeSlot} slots={carts.slotSummaries} onSelectSlot={setActiveSlot} />
          <div className="flex items-center gap-2">
            <div className="relative">
              <User size={14} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted" />
              <Select
                value={carts.customerId ?? ""}
                onChange={(e) => carts.setCustomer(e.target.value || null)}
                aria-label="Cliente de la venta"
                className="h-9 max-w-52 pl-8 text-xs"
              >
                <option value="">Público general</option>
                {customers.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </Select>
            </div>
            {/* En el teléfono la cámara va abajo, junto a Cobrar, al alcance del pulgar. */}
            <div className="hidden md:block">
              <Button variant="secondary" size="sm" onClick={() => setScannerOpen(true)}>
                <Camera size={14} /> Cámara
              </Button>
            </div>
          </div>
        </div>

        <div className="relative mt-2">
          <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
          <Input
            ref={searchRef}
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
            aria-label="Buscar producto"
            className="h-10 pl-9"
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
                  className="flex w-full items-center justify-between gap-3 rounded-lg p-2 text-left text-[13px] hover:bg-card"
                >
                  <span className="min-w-0">
                    <span className="block truncate font-semibold text-paper">{p.name}</span>
                    <span className={cn("block truncate text-[11px]", p.stock_milli <= 0 ? "text-danger" : "text-muted")}>
                      {p.barcode || p.internal_code || "sin código"} · {qty(p.stock_milli)} {p.unit} en existencia
                    </span>
                  </span>
                  <span className="shrink-0 font-semibold tabular-nums text-paper">{money(p.price_cents)}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Lista del carrito (adaptada para 1366×768 sin scroll vertical de la ventana) */}
      <div className="flex-1 space-y-2 overflow-y-auto px-4 py-3 md:px-6">
        {cart.length === 0 ? (
          <Empty icon={<ShoppingCart size={20} />} title="Carrito vacío" hint="Escanea o busca productos para iniciar la venta." />
        ) : (
          cart.map((item) => (
            <CartLine
              key={item.product.id}
              item={item}
              quote={lineQuoteByProductId.get(item.product.id)}
              onQty={(milli) => carts.setQty(item.product.id, milli)}
              onRemove={() => carts.removeItem(item.product.id)}
            />
          ))
        )}
      </div>

      {/* Total y botón de cobro */}
      <div className="border-t border-line bg-surface p-4 md:px-6">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Total venta</div>
            <div className="text-3xl font-extrabold tracking-tight tabular-nums text-paper">
              {carts.quoting && !carts.activeQuote ? "…" : money(carts.totalCents)}
            </div>
            {carts.quoteError && cart.length > 0 && (
              <div className="mt-1 max-w-md text-xs text-danger">No se pudo calcular el total: {carts.quoteError}</div>
            )}
          </div>
          <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setScannerOpen(true)}
            aria-label="Escanear con la cámara"
            className="grid h-14 w-14 shrink-0 place-items-center rounded-xl border border-line bg-card text-paper md:hidden"
          >
            <Camera size={24} />
          </button>
          <Button
            size="lg"
            onClick={() => setPaymentOpen(true)}
            disabled={!canCharge}
            className="h-14 min-w-36 px-6 text-base font-bold md:min-w-48 md:px-8"
          >
            {phone ? "Cobrar" : "Cobrar (F5)"}
          </Button>
          </div>
        </div>
      </div>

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
