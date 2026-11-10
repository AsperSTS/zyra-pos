import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { OrderDetail, QuoteLineResult } from "../api";
import type { Product } from "../bindings";
import { CartLine } from "./sell/CartLine";
import { OrderCard } from "./orders/OrderCard";

const producto = (unit: string): Product => ({
  id: "P1",
  barcode: "7501000000001",
  internal_code: "1001",
  name: "AGUA MINERAL",
  category: "BEBIDAS",
  price_cents: 1800,
  cost_cents: 1100,
  unit,
  stock_min_milli: 5000,
  stock_milli: 20000,
  active: true,
  barcodes: [],
});

const cotizacion = { unitPriceCents: 1800, netCents: 3600, subtotalCents: 3600, discountCents: 0, promoName: "2x1" } as QuoteLineResult;

describe("CartLine", () => {
  it("muestra precio, cantidad, promoción y total con nombres accesibles en los botones", () => {
    const html = renderToStaticMarkup(
      <CartLine item={{ product: producto("PIEZA"), qtyMilli: 2000 }} quote={cotizacion} onQty={() => {}} onRemove={() => {}} />,
    );
    expect(html).toContain("AGUA MINERAL");
    expect(html).toContain("$18.00");
    expect(html).toContain("2 PIEZA");
    expect(html).toContain("2x1");
    expect(html).toContain("$36.00");
    expect(html).toContain('aria-label="Quitar uno de AGUA MINERAL"');
    expect(html).toContain('aria-label="Agregar uno de AGUA MINERAL"');
    expect(html).toContain('aria-label="Quitar AGUA MINERAL del carrito"');
  });

  it("sin cotización usa el precio de lista del producto", () => {
    const html = renderToStaticMarkup(
      <CartLine item={{ product: producto("KG"), qtyMilli: 500 }} quote={undefined} onQty={() => {}} onRemove={() => {}} />,
    );
    expect(html).toContain("$18.00");
    expect(html).toContain("0.5 KG");
  });
});

const pedido = (over: Partial<OrderDetail>): OrderDetail =>
  ({
    id: "O1",
    kind: "layaway",
    status: "pending",
    customer_name: "María López",
    customer_phone: "5551234567",
    note: "Para el sábado",
    items: [{ name: "PIÑATA GRANDE", qty_milli: 1000, subtotal_cents: 25000 }],
    due_date: null,
    created_at: 1_799_928_000_000,
    total_cents: 25000,
    deposit_cents: 10000,
    balance_cents: 15000,
    ...over,
  }) as unknown as OrderDetail;

const acciones = { onReady: () => {}, onDeposit: () => {}, onDeliver: () => {}, onCancel: () => {} };

describe("OrderCard", () => {
  it("un apartado pendiente ofrece marcar listo, abonar, entregar y cancelar", () => {
    const html = renderToStaticMarkup(<OrderCard order={pedido({})} dueToday={false} overdue={false} {...acciones} />);
    for (const texto of ["Apartado", "Pendiente", "PIÑATA GRANDE", "$250.00", "$100.00", "$150.00", "«Para el sábado»"]) {
      expect(html).toContain(texto);
    }
    for (const boton of ["Marcar listo", "Abonar", "Entregar y cobrar", "Cancelar"]) expect(html).toContain(boton);
  });

  it("un pedido listo ya no ofrece marcar listo", () => {
    const html = renderToStaticMarkup(<OrderCard order={pedido({ status: "ready" })} dueToday overdue={false} {...acciones} />);
    expect(html).toContain("Listo para entrega");
    expect(html).toContain("Vence hoy");
    expect(html).not.toContain("Marcar listo");
  });

  it("entregado y cancelado no ofrecen acciones y dicen su estado", () => {
    const entregado = renderToStaticMarkup(
      <OrderCard order={pedido({ status: "delivered", delivered_at: 1_799_928_000_000 })} dueToday={false} overdue={false} {...acciones} />,
    );
    expect(entregado).toContain("Entregado");
    expect(entregado).not.toContain("Abonar");

    const cancelado = renderToStaticMarkup(
      <OrderCard
        order={pedido({ status: "cancelled", cancelled_at: 1_799_928_000_000, cancel_reason: "El cliente ya no lo quiso" })}
        dueToday={false}
        overdue={false}
        {...acciones}
      />,
    );
    expect(cancelado).toContain("El cliente ya no lo quiso");
    expect(cancelado).not.toContain("Entregar y cobrar");
  });
});
