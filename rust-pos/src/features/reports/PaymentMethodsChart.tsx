import { SegmentedBar } from "../../components/charts/SegmentedBar";
import { countLabel, money, paymentLabel } from "../../lib/format";

interface PaymentMethodSummary {
  method: string;
  total_cents: number;
  count: number;
}

/** Orden fijo: cada forma de pago conserva su color aunque cambie el rango (igual que en el Panel). */
const ORDER = ["efectivo", "tarjeta", "transferencia", "fiado", "anticipo", "mixto"];

export function PaymentMethodsChart({ methods }: { methods: PaymentMethodSummary[] }) {
  return (
    <SegmentedBar
      order={ORDER}
      empty="Sin cobros en el periodo seleccionado."
      segments={methods.map((m) => ({
        key: m.method,
        name: paymentLabel(m.method),
        value: m.total_cents,
        figure: money(m.total_cents),
        detail: countLabel(m.count, "ticket", "tickets"),
      }))}
    />
  );
}
