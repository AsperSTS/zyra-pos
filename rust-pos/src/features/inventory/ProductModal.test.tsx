import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { ProductModal } from "./ProductModal";
import type { Product } from "../../bindings";

const existingProduct: Product = {
  id: "P1",
  barcode: "750100000001",
  internal_code: "1001",
  name: "AZÚCAR 1KG",
  category: "ABARROTES",
  price_cents: 2500,
  cost_cents: 1900,
  unit: "KG",
  stock_min_milli: 5000,
  stock_milli: 15000,
  active: true,
  barcodes: [],
};

describe("ProductModal y confirmación antes → después (TS.8, R11, R17)", () => {
  it("renderiza formulario de alta rápida de producto nuevo", () => {
    const html = renderToStaticMarkup(
      <ProductModal
        open={true}
        onClose={() => undefined}
        product={null}
        onSaved={() => undefined}
      />,
    );
    expect(html).toContain("Nuevo producto");
    expect(html).toContain("Crear producto");
  });

  it("renderiza formulario de edición de producto existente", () => {
    const html = renderToStaticMarkup(
      <ProductModal
        open={true}
        onClose={() => undefined}
        product={existingProduct}
        onSaved={() => undefined}
      />,
    );
    expect(html).toContain("Editar producto");
    expect(html).toContain("Guardar cambios");
  });
});
