import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type QuoteCartResponse, type QuoteLineResult } from "../../api";
import type { Product } from "../../bindings";
import type { CartSlotSummary } from "./CartTabs";

export interface CartItem {
  product: Product;
  qtyMilli: number;
}

const SLOTS = [1, 2, 3, 4];
const emptyCarts = (): Record<number, CartItem[]> => ({ 1: [], 2: [], 3: [], 4: [] });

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

/** Lee los 4 carritos guardados (R27) descartando renglones dañados. */
async function loadSavedCarts(): Promise<Record<number, CartItem[]>> {
  const entries = await Promise.all(
    SLOTS.map(async (slot) => {
      const saved = await api.getPendingCart(slot - 1);
      const parsed: unknown = saved?.cart ?? [];
      return [slot, Array.isArray(parsed) ? (parsed as CartItem[]) : []] as const;
    }),
  );
  const carts = emptyCarts();
  for (const [slot, items] of entries) {
    carts[slot] = items.filter((i) => i && typeof i.qtyMilli === "number" && i.qtyMilli > 0 && i.product?.id);
  }
  return carts;
}

/**
 * Los 4 carritos de la caja (F1–F4): se guardan al cambiar (R27), se cotizan en el núcleo
 * (R3, R21, R22, R71) y se mantienen al día con el catálogo. El total que se cobra es siempre
 * el de la cotización vigente, nunca uno calculado aquí.
 */
export function useCarts(products: Product[]) {
  const [activeSlot, setActiveSlot] = useState(1);
  const [carts, setCarts] = useState<Record<number, CartItem[]>>(emptyCarts);
  const [quotes, setQuotes] = useState<Record<number, QuoteCartResponse | null>>({ 1: null, 2: null, 3: null, 4: null });
  const [quoting, setQuoting] = useState(false);
  const [quoteError, setQuoteError] = useState("");
  const loadedRef = useRef(false);
  // Si no se pudieron leer los carritos guardados, no se guarda nada encima: se perderían.
  const saveEnabledRef = useRef(true);
  const [loadFailed, setLoadFailed] = useState(false);

  const cart = carts[activeSlot] ?? [];
  const activeQuote = quotes[activeSlot] ?? null;

  useEffect(() => {
    let cancelled = false;
    void loadSavedCarts()
      .then((saved) => {
        if (cancelled) return;
        loadedRef.current = true;
        setCarts(saved);
      })
      .catch(() => {
        loadedRef.current = true;
        saveEnabledRef.current = false;
        setLoadFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // Los carritos guardados llevan una copia del producto: al recargar el catálogo se usa la
  // versión vigente (precio, nombre, unidad) y se quitan los productos dados de baja (R12).
  useEffect(() => {
    if (!loadedRef.current) return;
    const byId = new Map(products.map((p) => [p.id, p]));
    setCarts((prev) => refreshCarts(prev, byId));
  }, [products]);

  // Guarda la ranura activa y la cotiza en Rust.
  useEffect(() => {
    if (!loadedRef.current) return;
    let cancelled = false;
    const items = carts[activeSlot] ?? [];
    if (saveEnabledRef.current) {
      void api.savePendingCart(activeSlot - 1, `Carrito ${activeSlot}`, JSON.stringify(items)).catch(() => undefined);
    }

    if (items.length === 0) {
      setQuotes((prev) => ({ ...prev, [activeSlot]: null }));
      setQuoting(false);
      setQuoteError("");
      return;
    }

    setQuoting(true);
    api
      .quoteCart({
        items: items.map((i) => ({
          productId: i.product.id,
          code: i.product.barcode,
          name: i.product.name,
          qtyMilli: i.qtyMilli,
          unit: i.product.unit,
        })),
      })
      .then((res) => {
        if (cancelled) return;
        setQuotes((prev) => ({ ...prev, [activeSlot]: res }));
        setQuoteError("");
        setQuoting(false);
      })
      .catch((reason: unknown) => {
        if (cancelled) return;
        setQuotes((prev) => ({ ...prev, [activeSlot]: null }));
        setQuoteError(String(reason));
        setQuoting(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeSlot, carts]);

  const lineQuoteByProductId = useMemo(() => {
    const map = new Map<string, QuoteLineResult>();
    for (const line of activeQuote?.lines ?? []) {
      if (line.productId) map.set(line.productId, line);
    }
    return map;
  }, [activeQuote]);

  const slotSummaries: CartSlotSummary[] = useMemo(
    () =>
      SLOTS.map((slot) => ({
        slot,
        itemCount: (carts[slot] ?? []).length,
        totalCents: quotes[slot]?.totalCents ?? 0,
      })),
    [carts, quotes],
  );

  const addToCart = useCallback(
    (product: Product, deltaMilli = 1000) => {
      setCarts((prev) => {
        const current = prev[activeSlot] ?? [];
        const index = current.findIndex((i) => i.product.id === product.id);
        const existing = current[index];
        if (existing) {
          const updated = [...current];
          updated[index] = { ...existing, qtyMilli: existing.qtyMilli + deltaMilli };
          return { ...prev, [activeSlot]: updated };
        }
        return { ...prev, [activeSlot]: [...current, { product, qtyMilli: deltaMilli }] };
      });
    },
    [activeSlot],
  );

  /** Fija la cantidad de un renglón; cero o menos lo quita. */
  const setQty = (productId: string, milli: number) => {
    setCarts((prev) => {
      const current = prev[activeSlot] ?? [];
      const next =
        milli <= 0
          ? current.filter((i) => i.product.id !== productId)
          : current.map((i) => (i.product.id === productId ? { ...i, qtyMilli: milli } : i));
      return { ...prev, [activeSlot]: next };
    });
  };

  const clearActive = () => setCarts((prev) => ({ ...prev, [activeSlot]: [] }));

  return {
    activeSlot,
    setActiveSlot,
    cart,
    activeQuote,
    quoting,
    quoteError,
    loadFailed,
    // Solo se cobra con una cotización vigente del núcleo: nunca con un total viejo o en cero.
    canCharge: cart.length > 0 && !quoting && activeQuote !== null,
    totalCents: activeQuote?.totalCents ?? 0,
    lineQuoteByProductId,
    slotSummaries,
    addToCart,
    setQty,
    removeItem: (productId: string) => setQty(productId, 0),
    clearActive,
  };
}
