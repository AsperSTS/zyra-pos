import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type QuoteCartResponse, type QuoteLineResult } from "../../api";
import type { Product } from "../../bindings";
import type { CartSlotSummary } from "./CartTabs";

/** Descuento por porcentaje o por monto (nunca los dos). */
export type Discount = { percent?: number; amountCents?: number };

export interface CartItem {
  product: Product;
  qtyMilli: number;
  /** Descuento manual del renglón (R21). */
  discount?: Discount;
  /** Precio unitario fijado a mano y su motivo (R25). */
  priceCents?: number;
  priceReason?: string;
}

/** Lo que se puede cambiar de un renglón; `null` en un campo lo quita. */
export type ItemAdjust = { discount?: Discount | null; price?: { cents: number; reason: string } | null };

/** Un descuento válido: porcentaje entre 0 y 100 (sin llegar a 100) o un monto mayor que cero. */
export function cleanDiscount(value: unknown): Discount | undefined {
  if (!value || typeof value !== "object") return undefined;
  const { percent, amountCents } = value as Discount;
  if (typeof percent === "number" && percent > 0 && percent < 100) return { percent };
  if (typeof amountCents === "number" && amountCents > 0) return { amountCents: Math.round(amountCents) };
  return undefined;
}

const SLOTS = [1, 2, 3, 4];
const emptyCarts = (): Record<number, CartItem[]> => ({ 1: [], 2: [], 3: [], 4: [] });
type CartCustomers = Record<number, string | null>;
const noCustomers = (): CartCustomers => ({ 1: null, 2: null, 3: null, 4: null });
type CartDiscounts = Record<number, Discount | null>;
const noDiscounts = (): CartDiscounts => ({ 1: null, 2: null, 3: null, 4: null });

/**
 * Lo guardado de una ranura. Antes era solo la lista de artículos; ahora lleva también el
 * cliente del carrito. Se aceptan las dos formas para no perder carritos ya guardados.
 */
export function readSavedCart(saved: unknown): { items: CartItem[]; customerId: string | null; discount: Discount | null } {
  const record = saved && typeof saved === "object" && !Array.isArray(saved) ? (saved as Record<string, unknown>) : null;
  const rawItems: unknown = record ? record.items : saved;
  const items = (Array.isArray(rawItems) ? (rawItems as CartItem[]) : []).filter(
    (i) => i && typeof i.qtyMilli === "number" && i.qtyMilli > 0 && i.product?.id,
  );
  const customerId = record && typeof record.customerId === "string" && record.customerId ? record.customerId : null;
  const discount = cleanDiscount(record?.discount) ?? null;
  return { items: items.map((i) => ({ ...i, discount: cleanDiscount(i.discount) })), customerId, discount };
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

/** Lee los 4 carritos guardados (R27) con su cliente, descartando renglones dañados. */
async function loadSavedCarts(): Promise<{ carts: Record<number, CartItem[]>; customers: CartCustomers; discounts: CartDiscounts }> {
  const entries = await Promise.all(
    SLOTS.map(async (slot) => [slot, readSavedCart((await api.getPendingCart(slot - 1))?.cart)] as const),
  );
  const carts = emptyCarts();
  const customers = noCustomers();
  const discounts = noDiscounts();
  for (const [slot, saved] of entries) {
    carts[slot] = saved.items;
    customers[slot] = saved.customerId;
    discounts[slot] = saved.discount;
  }
  return { carts, customers, discounts };
}

/**
 * Los 4 carritos de la caja (F1–F4): se guardan al cambiar (R27), se cotizan en el núcleo
 * (R3, R21, R22, R71) y se mantienen al día con el catálogo. El total que se cobra es siempre
 * el de la cotización vigente, nunca uno calculado aquí.
 */
export function useCarts(products: Product[]) {
  const [activeSlot, setActiveSlot] = useState(1);
  const [carts, setCarts] = useState<Record<number, CartItem[]>>(emptyCarts);
  // Cliente de cada carrito: con él la cotización aplica su precio especial (R71) antes de cobrar.
  const [customerIds, setCustomerIds] = useState<CartCustomers>(noCustomers);
  // Descuento a toda la venta de cada carrito (se reparte en los renglones al cotizar y cobrar).
  const [discounts, setDiscounts] = useState<CartDiscounts>(noDiscounts);
  const [quotes, setQuotes] = useState<Record<number, QuoteCartResponse | null>>({ 1: null, 2: null, 3: null, 4: null });
  const [quoting, setQuoting] = useState(false);
  const [quoteError, setQuoteError] = useState("");
  const loadedRef = useRef(false);
  // Si no se pudieron leer los carritos guardados, no se guarda nada encima: se perderían.
  const saveEnabledRef = useRef(true);
  const [loadFailed, setLoadFailed] = useState(false);

  const cart = carts[activeSlot] ?? [];
  const customerId = customerIds[activeSlot] ?? null;
  const activeQuote = quotes[activeSlot] ?? null;

  useEffect(() => {
    let cancelled = false;
    void loadSavedCarts()
      .then((saved) => {
        if (cancelled) return;
        loadedRef.current = true;
        setCarts(saved.carts);
        setCustomerIds(saved.customers);
        setDiscounts(saved.discounts);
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
    const slotCustomerId = customerIds[activeSlot] ?? null;
    const slotDiscount = discounts[activeSlot] ?? null;
    if (saveEnabledRef.current) {
      void api
        .savePendingCart(activeSlot - 1, `Carrito ${activeSlot}`, JSON.stringify({ items, customerId: slotCustomerId, discount: slotDiscount }))
        .catch(() => undefined);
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
          priceOverrideCents: i.priceCents ?? null,
          discount: i.discount ?? null,
        })),
        cartDiscount: slotDiscount,
        customerId: slotCustomerId,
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
  }, [activeSlot, carts, customerIds, discounts]);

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
    // Sin renglones no queda descuento a la venta: no debe reaparecer en la venta siguiente.
    if (milli <= 0 && cart.length === 1 && cart[0]?.product.id === productId) setDiscounts((prev) => ({ ...prev, [activeSlot]: null }));
  };

  /** Descuento o precio manual de un renglón (`null` lo quita). Una cantidad nueva conserva el ajuste. */
  const adjustItem = (productId: string, change: ItemAdjust) => {
    setCarts((prev) => ({
      ...prev,
      [activeSlot]: (prev[activeSlot] ?? []).map((item) => {
        if (item.product.id !== productId) return item;
        const next = { ...item };
        if (change.discount !== undefined) next.discount = cleanDiscount(change.discount);
        if (change.price !== undefined) {
          next.priceCents = change.price?.cents;
          next.priceReason = change.price?.reason;
        }
        return next;
      }),
    }));
  };
  const setCartDiscount = (discount: Discount | null) => setDiscounts((prev) => ({ ...prev, [activeSlot]: cleanDiscount(discount) ?? null }));

  /** Vacía el carrito activo y suelta su cliente y su descuento: la siguiente venta empieza limpia. */
  const clearActive = () => {
    setCarts((prev) => ({ ...prev, [activeSlot]: [] }));
    setCustomerIds((prev) => ({ ...prev, [activeSlot]: null }));
    setDiscounts((prev) => ({ ...prev, [activeSlot]: null }));
  };
  const setCustomer = (id: string | null) => setCustomerIds((prev) => ({ ...prev, [activeSlot]: id }));

  return {
    activeSlot,
    setActiveSlot,
    cart,
    customerId,
    setCustomer,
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
    adjustItem,
    cartDiscount: discounts[activeSlot] ?? null,
    setCartDiscount,
    removeItem: (productId: string) => setQty(productId, 0),
    clearActive,
  };
}
