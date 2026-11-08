import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { SellScreen } from "./SellScreen";
import type { Product } from "../../bindings";

const sampleProduct: Product = {
  id: "P1",
  barcode: "750100000001",
  internal_code: "1001",
  name: "REFRESCO 600ML",
  category: "BEBIDAS",
  price_cents: 1800,
  cost_cents: 1200,
  unit: "PIEZA",
  stock_min_milli: 5000,
  stock_milli: 20000,
  active: true,
  barcodes: [],
};

describe("SellScreen (TS.8, R24, R27, R71)", () => {
  it("renderiza las 4 pestañas de carrito (F1-F4) y el panel de cobro inicial", () => {
    const html = renderToStaticMarkup(
      <SellScreen
        products={[sampleProduct]}
        customers={[]}
        reload={async () => undefined}
      />,
    );

    expect(html).toContain("Carrito vacío");
    expect(html).toContain("Cobrar (F5)");
    expect(html).toContain("$0.00");
    expect(html).toContain("F1");
    expect(html).toContain("F2");
    expect(html).toContain("F3");
    expect(html).toContain("F4");
  });
});
