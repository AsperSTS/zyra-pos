import { describe, expect, it } from "vitest";
import { initials, money, parseMoney, parseQty, paymentLabel, qty, unitPrice } from "./format";
import { formatLastSync } from "../components/LinkBar";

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

  // T4.5: Alerta amarilla si última sincronización > 24h
  it("formatea última sincronización y marca aviso si supera 24 horas", () => {
    const now = 100000000;
    // Hace 10 segundos
    expect(formatLastSync(now - 10000, now)).toEqual({
      text: "Última sincronización: hace un momento",
      isWarning: false,
    });

    // Hace 45 minutos
    expect(formatLastSync(now - 45 * 60 * 1000, now)).toEqual({
      text: "Última sincronización: hace 45 min",
      isWarning: false,
    });

    // Hace 5 horas
    expect(formatLastSync(now - 5 * 3600 * 1000, now)).toEqual({
      text: "Última sincronización: hace 5 h",
      isWarning: false,
    });

    // Hace 26 horas (> 24h: aviso amarillo activado)
    expect(formatLastSync(now - 26 * 3600 * 1000, now)).toEqual({
      text: "Última sincronización: hace 26 h",
      isWarning: true,
    });
  });
});
