import { useMemo, useState } from "react";
import { api, type CreatePromotionInput, type PromotionItem } from "../../api";
import type { Product } from "../../bindings";
import { useToast } from "../../components/ui";
import { includesFolded, parseMoney } from "../../lib/format";
import { toIsoDate } from "../../components/DatePicker";

export type PromoType = "2x1" | "3x2" | "nxm" | "mayoreo" | "precio_cliente";
export type PromoStep = 1 | 2 | 3 | 4;

/** Valores iniciales de cada tipo: cuánto lleva, cuánto paga y el nombre sugerido. */
const TYPE_DEFAULTS: Record<PromoType, { buy?: number; pay?: number; name: string }> = {
  "2x1": { buy: 2, pay: 1, name: "Promoción 2x1" },
  "3x2": { buy: 3, pay: 2, name: "Promoción 3x2" },
  nxm: { buy: 4, pay: 3, name: "Promoción N por M" },
  mayoreo: { name: "Precio de mayoreo" },
  precio_cliente: { name: "Precio especial de cliente" },
};

/** Lo que el asistente necesita saber para validar un paso o armar la promoción. */
export interface PromotionDraft {
  promoType: PromoType;
  name: string;
  selectedProductIds: string[];
  selectedCustomerId: string;
  buyQty: number;
  payQty: number;
  minWholesalePieces: number;
  wholesalePriceStr: string;
  specialPriceStr: string;
  startDate: string;
  endDate: string;
}

/** Mensaje de lo que falta en el paso `step`, o `null` si se puede avanzar. */
export function stepProblem(step: PromoStep, d: PromotionDraft): string | null {
  if (step === 2) {
    if (d.promoType === "precio_cliente" && !d.selectedCustomerId) return "Seleccione un cliente para esta promoción.";
    if (d.selectedProductIds.length === 0) return "Seleccione al menos un producto.";
  }
  if (step === 3) {
    if (d.promoType === "mayoreo") return parseMoney(d.wholesalePriceStr) <= 0 ? "Ingrese un precio de mayoreo válido." : null;
    if (d.promoType === "precio_cliente") return parseMoney(d.specialPriceStr) <= 0 ? "Ingrese un precio especial válido." : null;
    if (d.buyQty <= d.payQty || d.payQty < 1) return "La cantidad a llevar debe ser mayor a la cantidad a pagar.";
  }
  return null;
}

/** La promoción tal como la recibe el núcleo (precios en centavos, sin flotantes). */
export function buildPromotionInput(d: PromotionDraft): CreatePromotionInput {
  const isNxm = d.promoType === "2x1" || d.promoType === "3x2" || d.promoType === "nxm";
  const kind = isNxm ? "n_por_m" : d.promoType === "mayoreo" ? "wholesale" : "customer_price";
  const rulePayload: Record<string, unknown> = isNxm
    ? { buy: d.buyQty, pay: d.payQty }
    : d.promoType === "mayoreo"
      ? { min_qty_milli: d.minWholesalePieces * 1000, wholesale_price_cents: parseMoney(d.wholesalePriceStr) }
      : { customer_id: d.selectedCustomerId, special_price_cents: parseMoney(d.specialPriceStr) };
  return {
    name: d.name.trim(),
    kind,
    rulePayload,
    startAt: d.startDate ? new Date(d.startDate).getTime() : null,
    endAt: d.endDate ? new Date(d.endDate).getTime() : null,
    productIds: d.selectedProductIds,
  };
}

function msToIso(ms: number | null | undefined): string {
  if (!ms) return "";
  const d = new Date(ms);
  return toIsoDate(d.getFullYear(), d.getMonth(), d.getDate());
}

function draftFromPromotion(p: PromotionItem): PromotionDraft {
  const rule = (p.rulePayload ?? {}) as Record<string, unknown>;
  const buy = Number(rule.buy ?? rule.buy_qty ?? 2);
  const pay = Number(rule.pay ?? rule.pay_qty ?? 1);
  let promoType: PromoType = "2x1";
  if (p.kind === "wholesale" || p.kind === "mayoreo") promoType = "mayoreo";
  else if (p.kind === "customer_price" || p.kind === "precio_cliente") promoType = "precio_cliente";
  else if (buy === 3 && pay === 2) promoType = "3x2";
  else if (buy === 2 && pay === 1) promoType = "2x1";
  else promoType = "nxm";

  const minWholesalePieces = Math.max(2, Math.round(Number(rule.min_qty_milli ?? 12000) / 1000));
  const wholesaleCents = Number(rule.wholesale_price_cents ?? 0);
  const specialCents = Number(rule.special_price_cents ?? 0);
  return {
    promoType,
    name: p.name,
    selectedProductIds: [...p.productIds],
    selectedCustomerId: String(rule.customer_id ?? ""),
    buyQty: buy,
    payQty: pay,
    minWholesalePieces,
    wholesalePriceStr: wholesaleCents > 0 ? (wholesaleCents / 100).toFixed(2) : "",
    specialPriceStr: specialCents > 0 ? (specialCents / 100).toFixed(2) : "",
    startDate: msToIso(p.startAt),
    endDate: msToIso(p.endAt),
  };
}

/** Estado y reglas del asistente "Nueva promoción": 4 pasos, cada uno se valida antes de avanzar. */
export function usePromotionForm({
  products,
  initial,
  onCreated,
  onClose,
}: {
  products: Product[];
  initial?: PromotionItem | null;
  onCreated: () => Promise<void>;
  onClose: () => void;
}) {
  const toast = useToast();
  const seed = useMemo(() => (initial ? draftFromPromotion(initial) : null), [initial]);
  const [step, setStep] = useState<PromoStep>(1);
  const [submitting, setSubmitting] = useState(false);
  const [promoType, setPromoType] = useState<PromoType>(seed?.promoType ?? "2x1");
  const [name, setName] = useState(seed?.name ?? TYPE_DEFAULTS["2x1"].name);
  const [selectedProductIds, setSelectedProductIds] = useState<string[]>(seed?.selectedProductIds ?? []);
  const [selectedCustomerId, setSelectedCustomerId] = useState(seed?.selectedCustomerId ?? "");
  const [productQuery, setProductQuery] = useState("");
  const [buyQty, setBuyQty] = useState(seed?.buyQty ?? 2);
  const [payQty, setPayQty] = useState(seed?.payQty ?? 1);
  const [minWholesalePieces, setMinWholesalePieces] = useState(seed?.minWholesalePieces ?? 12);
  const [wholesalePriceStr, setWholesalePriceStr] = useState(seed?.wholesalePriceStr ?? "");
  const [specialPriceStr, setSpecialPriceStr] = useState(seed?.specialPriceStr ?? "");
  const [startDate, setStartDate] = useState(seed?.startDate ?? "");
  const [endDate, setEndDate] = useState(seed?.endDate ?? "");

  const filteredProducts = useMemo(() => {
    const q = productQuery.trim();
    const found = q ? products.filter((p) => includesFolded(p.name, q) || includesFolded(p.barcode, q)) : products;
    return found.slice(0, 30);
  }, [products, productQuery]);

  const selectType = (type: PromoType) => {
    const defaults = TYPE_DEFAULTS[type];
    setPromoType(type);
    setName(defaults.name);
    if (defaults.buy !== undefined) setBuyQty(defaults.buy);
    if (defaults.pay !== undefined) setPayQty(defaults.pay);
    if (type === "mayoreo") setMinWholesalePieces(12);
  };

  const toggleProduct = (id: string) =>
    setSelectedProductIds((prev) => (prev.includes(id) ? prev.filter((p) => p !== id) : [...prev, id]));

  const draft: PromotionDraft = {
    promoType,
    name,
    selectedProductIds,
    selectedCustomerId,
    buyQty,
    payQty,
    minWholesalePieces,
    wholesalePriceStr,
    specialPriceStr,
    startDate,
    endDate,
  };

  const next = () => {
    const problem = stepProblem(step, draft);
    if (problem) {
      toast(problem, "error");
      return;
    }
    if (step < 4) setStep((s) => (s + 1) as PromoStep);
  };

  const back = () => {
    if (step > 1) setStep((s) => (s - 1) as PromoStep);
  };

  const submit = async () => {
    if (!name.trim()) {
      toast("El nombre de la promoción es obligatorio.", "error");
      return;
    }
    setSubmitting(true);
    try {
      await api.createPromotion(buildPromotionInput(draft));
      if (initial) {
        await api.deletePromotion(initial.id);
      }
      toast(initial ? "Promoción actualizada" : "Promoción creada", "success");
      await onCreated();
      onClose();
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setSubmitting(false);
    }
  };

  return {
    step,
    submitting,
    promoType,
    name,
    setName,
    selectedProductIds,
    selectedCustomerId,
    setSelectedCustomerId,
    productQuery,
    setProductQuery,
    filteredProducts,
    buyQty,
    setBuyQty,
    payQty,
    setPayQty,
    minWholesalePieces,
    setMinWholesalePieces,
    wholesalePriceStr,
    setWholesalePriceStr,
    specialPriceStr,
    setSpecialPriceStr,
    startDate,
    setStartDate,
    endDate,
    setEndDate,
    selectType,
    toggleProduct,
    next,
    back,
    submit,
  };
}

export type PromotionForm = ReturnType<typeof usePromotionForm>;
