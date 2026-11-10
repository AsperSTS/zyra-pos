import { describe, expect, it } from "vitest";
import { toSaleForReturn } from "./api";

// R31–R34a: la venta para devolución llega del núcleo en camelCase con renglones en `lines`
describe("contrato de devolución", () => {
  it("convierte la forma del núcleo a la de la pantalla sin perder cantidades ni montos", () => {
    const sale = toSaleForReturn({
      saleId: "S1",
      folio: "96C9-00001",
      createdAt: 1,
      totalCents: 2200,
      paymentMethod: "efectivo",
      customerId: null,
      customerName: "",
      refundedTotalCents: 200,
      lines: [
        {
          saleItemId: "L1",
          productId: "P1",
          name: "REFRESCO",
          qtyMilli: 2000,
          availableQtyMilli: 1000,
          unitPriceCents: 1100,
          paidCents: 2200,
          availableAmountCents: 1100,
        },
      ],
    });
    expect(sale.id).toBe("S1");
    expect(sale.remaining_cents).toBe(2000);
    expect(sale.items).toHaveLength(1);
    expect(sale.items[0]).toMatchObject({ id: "L1", available_qty_milli: 1000, available_cents: 1100 });
  });
});
