import { countLabel, money, paymentLabel } from "../../lib/format";
import { Badge } from "../../components/ui";

interface PaymentMethodSummary {
  method: string;
  total_cents: number;
  count: number;
}

export function PaymentMethodsChart({ methods }: { methods: PaymentMethodSummary[] }) {
  const totalCents = methods.reduce((acc, m) => acc + m.total_cents, 0);

  if (methods.length === 0) {
    return (
      <div className="py-6 text-center text-xs text-muted">
        Sin cobros en el periodo seleccionado.
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {methods.map((item) => {
        const pct = totalCents > 0 ? Math.round((item.total_cents / totalCents) * 100) : 0;
        return (
          <div key={item.method} className="space-y-1">
            <div className="flex items-center justify-between text-xs">
              <span className="font-semibold">{paymentLabel(item.method)}</span>
              <div className="flex items-center gap-2">
                <Badge>{countLabel(item.count, "ticket", "tickets")}</Badge>
                <span className="font-bold tabular-nums">{money(item.total_cents)}</span>
                <span className="w-8 text-right text-[11px] text-muted">{pct}%</span>
              </div>
            </div>
            <div className="h-2 w-full overflow-hidden rounded-full bg-ink border border-line">
              <div
                className="h-full rounded-full bg-lime/70 transition-all duration-300"
                style={{ width: `${Math.max(2, pct)}%` }}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
}
