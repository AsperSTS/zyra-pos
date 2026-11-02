import { describe, expect, it } from "vitest";
import { initials, money, parseMoney, parseQty, paymentLabel, qty, unitPrice } from "./format";

describe("formato de datos", () => {
  // R1: Dinero en centavos
  it("formatea centavos a moneda correctamente", () => {
    const formatted = money(1250);
    expect(formatted).toContain("12.50");
  });

  // R1: Dinero en centavos
  it("convierte texto de moneda a centavos enteros", () => {
    expect(parseMoney("12.50")).toBe(1250);
    expect(parseMoney("$100.00")).toBe(10000);
  });

  // R2: Cantidades en milésimas
  it("formatea milésimas a cantidad decimal", () => {
    expect(qty(1500)).toBe("1.5");
  });

  // R2: Cantidades en milésimas
  it("convierte texto de cantidad a milésimas", () => {
    expect(parseQty("1.5")).toBe(1500);
  });

  // R3: Redondeo de importe
  it("calcula importe unitario redondeado", () => {
    expect(unitPrice(1000, 1500)).toBe(1500);
  });

  it("devuelve la etiqueta del método de pago en español", () => {
    expect(paymentLabel("efectivo")).toBe("Efectivo");
    expect(paymentLabel("tarjeta")).toBe("Tarjeta");
  });

  it("extrae las iniciales de un nombre", () => {
    expect(initials("Juan Perez")).toBe("JP");
  });
});
