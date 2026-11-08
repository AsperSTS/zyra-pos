import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { RefundModal } from "./RefundModal";

describe("RefundModal (TS.8, R31-R34a)", () => {
  it("no renderiza nada cuando saleId es nulo y renderiza estado de carga con saleId", () => {
    const emptyHtml = renderToStaticMarkup(
      <RefundModal
        open={true}
        saleId={null}
        onClose={() => undefined}
        onSaved={() => undefined}
      />,
    );
    expect(emptyHtml).toBe("");

    const loadingHtml = renderToStaticMarkup(
      <RefundModal
        open={true}
        saleId="S-100"
        onClose={() => undefined}
        onSaved={() => undefined}
      />,
    );
    expect(loadingHtml).toContain("Devolución de mercancía (R31–R34a)");
    expect(loadingHtml).toContain("Reembolsar $0.00");
  });
});
