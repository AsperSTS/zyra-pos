import { describe, expect, it } from "vitest";
import { buildPromotionInput, stepProblem, type PromotionDraft } from "./usePromotionForm";

const base: PromotionDraft = {
  promoType: "2x1",
  name: "  Promo  ",
  selectedProductIds: ["P1"],
  selectedCustomerId: "",
  buyQty: 2,
  payQty: 1,
  minWholesalePieces: 12,
  wholesalePriceStr: "",
  specialPriceStr: "",
  startDate: "",
  endDate: "",
};

// R71: las promociones se validan antes de guardarse y los precios viajan en centavos
describe("asistente de promociones", () => {
  it("exige producto y, en precio de cliente, también cliente", () => {
    expect(stepProblem(2, { ...base, selectedProductIds: [] })).toBe("Seleccione al menos un producto.");
    expect(stepProblem(2, { ...base, promoType: "precio_cliente" })).toBe("Seleccione un cliente para esta promoción.");
    expect(stepProblem(2, base)).toBeNull();
  });

  it("valida los valores de cada tipo", () => {
    expect(stepProblem(3, { ...base, buyQty: 2, payQty: 2 })).toContain("llevar debe ser mayor");
    expect(stepProblem(3, { ...base, buyQty: 3, payQty: 0 })).toContain("llevar debe ser mayor");
    expect(stepProblem(3, { ...base, buyQty: 3, payQty: 2 })).toBeNull();
    expect(stepProblem(3, { ...base, promoType: "mayoreo" })).toContain("mayoreo");
    expect(stepProblem(3, { ...base, promoType: "mayoreo", wholesalePriceStr: "9.50" })).toBeNull();
    expect(stepProblem(3, { ...base, promoType: "precio_cliente", specialPriceStr: "0" })).toContain("especial");
  });

  it("arma la regla en centavos y milésimas, sin flotantes", () => {
    const nxm = buildPromotionInput(base);
    expect(nxm).toMatchObject({ name: "Promo", kind: "n_por_m", rulePayload: { buy: 2, pay: 1 }, productIds: ["P1"] });

    const mayoreo = buildPromotionInput({ ...base, promoType: "mayoreo", wholesalePriceStr: "1,234.50", minWholesalePieces: 6 });
    expect(mayoreo.kind).toBe("wholesale");
    expect(mayoreo.rulePayload).toEqual({ min_qty_milli: 6000, wholesale_price_cents: 123450 });

    const cliente = buildPromotionInput({ ...base, promoType: "precio_cliente", selectedCustomerId: "C1", specialPriceStr: "0.29" });
    expect(cliente.kind).toBe("customer_price");
    expect(cliente.rulePayload).toEqual({ customer_id: "C1", special_price_cents: 29 });
  });
});
