import { describe, expect, it } from "vitest";
import {
  cashMoveSchema,
  customerSchema,
  openCashSchema,
  paymentSchema,
  productSchema,
  setupSchema,
  stockReceiveSchema,
} from "./index";

describe("validación de esquemas de formularios (TS.7, TS.8)", () => {
  it("valida alta y edición de producto rechazando precios <= 0 o nombres vacíos", () => {
    expect(productSchema.safeParse({ name: "", priceCents: 1500 }).success).toBe(false);
    expect(productSchema.safeParse({ name: "SABRITAS", priceCents: 0 }).success).toBe(false);
    expect(productSchema.safeParse({ name: "SABRITAS", priceCents: -100 }).success).toBe(false);
    expect(
      productSchema.safeParse({ name: "SABRITAS", priceCents: 1500, costCents: -1 }).success,
    ).toBe(false);

    const valid = productSchema.safeParse({
      name: "  SABRITAS 45G  ",
      priceCents: 1800,
      costCents: 1200,
      stockMinMilli: 5000,
      initialStockMilli: 10000,
    });
    expect(valid.success).toBe(true);
    if (valid.success) {
      expect(valid.data.name).toBe("SABRITAS 45G");
    }
  });

  it("valida cliente y código postal fiscal opcional de 5 dígitos", () => {
    expect(customerSchema.safeParse({ name: "   " }).success).toBe(false);
    expect(customerSchema.safeParse({ name: "JUAN", taxZip: "123" }).success).toBe(false);
    expect(customerSchema.safeParse({ name: "JUAN", taxZip: "64000" }).success).toBe(true);
  });

  it("valida apertura y movimientos de caja (R39)", () => {
    expect(openCashSchema.safeParse({ openingCents: -10 }).success).toBe(false);
    expect(openCashSchema.safeParse({ openingCents: 0 }).success).toBe(true);
    expect(cashMoveSchema.safeParse({ kind: "in", amountCents: 0, reason: "cambio" }).success).toBe(
      false,
    );
    expect(cashMoveSchema.safeParse({ kind: "out", amountCents: 500, reason: "  " }).success).toBe(
      false,
    );
    expect(
      cashMoveSchema.safeParse({ kind: "out", amountCents: 500, reason: "retiro" }).success,
    ).toBe(true);
  });

  it("valida entrada de mercancía y estrategia de precio (R13, R17)", () => {
    expect(
      stockReceiveSchema.safeParse({
        productId: "p1",
        qtyMilli: 0,
        priceStrategy: "KEEP",
      }).success,
    ).toBe(false);

    expect(
      stockReceiveSchema.safeParse({
        productId: "p1",
        qtyMilli: 1000,
        priceStrategy: "ALL",
        newPriceCents: 0,
      }).success,
    ).toBe(false);

    expect(
      stockReceiveSchema.safeParse({
        productId: "p1",
        qtyMilli: 1000,
        priceStrategy: "NEW_ONLY",
        newPriceCents: 2500,
      }).success,
    ).toBe(true);
  });

  it("valida abonos de clientes y configuración inicial (R50)", () => {
    expect(
      paymentSchema.safeParse({ customerId: "c1", amountCents: 0, method: "efectivo" }).success,
    ).toBe(false);
    expect(
      paymentSchema.safeParse({ customerId: "c1", amountCents: 5000, method: "efectivo" }).success,
    ).toBe(true);

    expect(
      setupSchema.safeParse({ businessName: "Mi Tienda", ownerName: "Ana", pin: "1111" }).success,
    ).toBe(false);
    expect(
      setupSchema.safeParse({ businessName: "Mi Tienda", ownerName: "Ana", pin: "4826" }).success,
    ).toBe(true);
  });
});
