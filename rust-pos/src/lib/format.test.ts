import { describe, expect, it } from "vitest";
import { countLabel, dayLabel, foldText, includesFolded, initials, money, parseMoney, parseQty, paymentLabel, qty, roleLabel, severityLabel, unitPrice } from "./format";
import { formatLastSync } from "../features/link";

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

  // R1: sin flotantes; separador de miles y coma decimal
  it("convierte montos con miles, coma decimal y redondeo sin perder centavos", () => {
    expect(parseMoney("1,234.50")).toBe(123450);
    expect(parseMoney("12,5")).toBe(1250);
    expect(parseMoney("0.29")).toBe(29);
    expect(parseMoney("12.")).toBe(1200);
    expect(parseMoney("1.005")).toBe(101);
    expect(parseMoney("abc")).toBe(0);
    expect(parseMoney("1.2.3")).toBe(0);
    expect(parseMoney("1,234")).toBe(123400);
    expect(parseQty("0.3505")).toBe(351);
    expect(parseQty("0,350")).toBe(350);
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

  it("traduce también el pago mixto y el anticipo, y deja pasar uno desconocido", () => {
    expect(paymentLabel("mixto")).toBe("Pago mixto");
    expect(paymentLabel("anticipo")).toBe("Anticipo");
    expect(paymentLabel("transferencia")).toBe("Transferencia");
    expect(paymentLabel("vale")).toBe("vale");
  });

  it("la severidad de un aviso sale en español con acento y mayúscula", () => {
    expect(severityLabel("atencion")).toBe("Atención");
    expect(severityLabel("urgente")).toBe("Urgente");
    expect(severityLabel("info")).toBe("Información");
    expect(severityLabel("bueno")).toBe("Bien");
    expect(severityLabel("otra")).toBe("otra");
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

describe("español", () => {
  it("compara búsquedas sin acentos ni mayúsculas en ambos sentidos", () => {
    expect(includesFolded("JOSÉ PÉREZ", "jose")).toBe(true);
    expect(includesFolded("José", "JOSÉ")).toBe(true);
    expect(includesFolded("PIÑATA", "pinata")).toBe(true);
    expect(includesFolded("Piñata", "piñ")).toBe(true);
    expect(includesFolded(null, "x")).toBe(false);
    expect(includesFolded("Café", "te")).toBe(false);
    expect(foldText("ÁÉÍÓÚÜÑ")).toBe("aeiouun");
  });

  it("muestra el día primero y el mes en español", () => {
    expect(dayLabel("2026-11-10")).toBe("10 nov");
    expect(dayLabel("2027-01-05")).toBe("5 ene");
    expect(dayLabel("no es fecha")).toBe("no es fecha");
  });

  it("usa singular y plural", () => {
    expect(countLabel(1, "artículo", "artículos")).toBe("1 artículo");
    expect(countLabel(0, "artículo", "artículos")).toBe("0 artículos");
    expect(countLabel(3, "ticket", "tickets")).toBe("3 tickets");
  });

  it("da el rol en español", () => {
    expect(roleLabel("owner")).toBe("Dueño");
    expect(roleLabel("cajero")).toBe("Cajero");
  });
});

import { dayAxisLabels, periodBounds, periodLabel } from "./format";

describe("periodos concretos", () => {
  it("nombra meses y años como se leen", () => {
    expect(periodLabel("2026-04")).toBe("Abril 2026");
    expect(periodLabel("2025")).toBe("2025");
  });

  it("un mes va de su primer instante al último, en hora local", () => {
    const [from, to] = periodBounds("2026-02");
    expect(new Date(from).getDate()).toBe(1);
    expect(new Date(from).getMonth()).toBe(1);
    expect(new Date(to).getMonth()).toBe(1);
    expect(new Date(to + 1).getMonth()).toBe(2);
  });

  it("un año va del 1 de enero al 31 de diciembre", () => {
    const [from, to] = periodBounds("2025");
    expect(new Date(from).getFullYear()).toBe(2025);
    expect(new Date(to).getFullYear()).toBe(2025);
    expect(new Date(to + 1).getFullYear()).toBe(2026);
  });

  it("el eje lleva el año solo cuando el periodo cruza de año", () => {
    expect(dayAxisLabels(["2026-04-06", "2026-04-09"])).toEqual(["6 abr", "9 abr"]);
    expect(dayAxisLabels(["2025-04-06", "2026-04-09"])).toEqual(["6 abr 2025", "9 abr 2026"]);
  });
});
