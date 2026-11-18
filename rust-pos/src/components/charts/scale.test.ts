import { describe, expect, it } from "vitest";
import { axisTicks, labelIndexes, moneyCompact, niceMax } from "./scale";

describe("escalas de las gráficas", () => {
  it("el tope del eje es un número redondo que cubre el máximo", () => {
    expect(niceMax(0)).toBe(1);
    expect(niceMax(87_300)).toBe(100_000);
    expect(niceMax(180_000)).toBe(200_000);
    expect(niceMax(430_000)).toBe(500_000);
    expect(niceMax(220_000)).toBe(300_000);
    expect(axisTicks(430_000)).toEqual([0, 250_000, 500_000]);
  });

  it("el dinero compacto se lee sin contar ceros", () => {
    expect(moneyCompact(85_000)).toBe("$850");
    expect(moneyCompact(120_000)).toBe("$1.2 mil");
    expect(moneyCompact(1_200_000)).toBe("$12 mil");
    expect(moneyCompact(125_000_000)).toBe("$1.3 M");
  });

  it("bajo el eje van todas las etiquetas si caben y, si no, primera, última y repartidas", () => {
    expect(labelIndexes(5, 7)).toEqual([0, 1, 2, 3, 4]);
    expect(labelIndexes(31, 4)).toEqual([0, 10, 20, 30]);
  });

  it("las etiquetas de los días del mes van a la misma distancia", () => {
    // Días 1, 6, 11, 16, 21, 26 y 30: antes salían 1, 4, 6, 9, 12, 14…
    expect(labelIndexes(30, 12)).toEqual([0, 5, 10, 15, 20, 25, 29]);
    expect(labelIndexes(30, 5)).toEqual([0, 10, 20, 29]);
  });
});
