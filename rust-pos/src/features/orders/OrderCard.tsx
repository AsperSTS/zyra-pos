import { Calendar, CheckCircle2 } from "lucide-react";
import type { OrderDetail, OrderItem } from "../../api";
import { Badge, Button, Card } from "../../components/ui";
import { dateTime, money, qty } from "../../lib/format";

const STATUS: Record<string, { label: string; tone: "lime" | "muted" | "danger" }> = {
  pending: { label: "Pendiente", tone: "muted" },
  ready: { label: "Listo para entrega", tone: "lime" },
  delivered: { label: "Entregado", tone: "muted" },
  cancelled: { label: "Cancelado", tone: "danger" },
};

/** Un apartado o encargo con su resumen de dinero y las acciones que su estado permite. */
export function OrderCard({
  order,
  dueToday,
  overdue,
  onReady,
  onDeposit,
  onDeliver,
  onCancel,
}: {
  order: OrderDetail;
  dueToday: boolean;
  overdue: boolean;
  onReady: () => void;
  onDeposit: () => void;
  onDeliver: () => void;
  onCancel: () => void;
}) {
  const open = order.status === "pending" || order.status === "ready";
  const status = STATUS[order.status] ?? STATUS.pending!;

  return (
    <Card className={`flex flex-col justify-between gap-3 border p-4 ${dueToday && open ? "border-warn/50 bg-warn/5" : ""}`}>
      <div>
        <div className="mb-2 flex items-start justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <Badge tone={order.kind === "layaway" ? "lime" : "muted"}>{order.kind === "layaway" ? "Apartado" : "Encargo"}</Badge>
            <Badge tone={status.tone}>{status.label}</Badge>
            {dueToday && open && <Badge tone="danger">Vence hoy</Badge>}
            {overdue && <Badge tone="danger">Vencido</Badge>}
          </div>
          <span className="font-mono text-[10px] text-muted">{dateTime(order.created_at)}</span>
        </div>

        <div className="mb-2 flex items-baseline justify-between gap-2">
          <div className="text-sm font-bold text-paper">
            {order.customer_name}{" "}
            {order.customer_phone && <span className="text-xs font-normal text-muted">({order.customer_phone})</span>}
          </div>
          {order.due_date && (
            <div className="flex items-center gap-1 text-xs text-muted">
              <Calendar size={13} />
              <span>Entrega: {new Date(order.due_date).toLocaleDateString("es-MX")}</span>
            </div>
          )}
        </div>

        <div className="mb-2 space-y-1 rounded-xl border border-line bg-surface/50 p-2.5 text-xs">
          {order.items.map((it: OrderItem, idx: number) => (
            <div key={idx} className="flex justify-between text-paper">
              <span>
                {qty(it.qty_milli)} × {it.name}
              </span>
              <span className="font-mono text-muted">{money(it.subtotal_cents)}</span>
            </div>
          ))}
        </div>

        {order.note && <p className="mb-2 text-xs italic text-muted">«{order.note}»</p>}

        <div className="grid grid-cols-3 gap-2 rounded-xl border border-line bg-card p-2.5 text-xs">
          <Amount label="Total" cents={order.total_cents} className="text-paper" />
          <Amount label="Anticipo" cents={order.deposit_cents} className="text-muted" />
          <Amount label="Saldo" cents={order.balance_cents} className={order.balance_cents > 0 ? "font-bold text-lime" : "text-muted"} />
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-end gap-2 border-t border-line pt-3">
        {order.status === "pending" && (
          <Button size="sm" variant="secondary" onClick={onReady}>
            <CheckCircle2 size={14} /> Marcar listo
          </Button>
        )}
        {open && (
          <>
            <Button size="sm" variant="secondary" onClick={onDeposit}>
              Abonar
            </Button>
            <Button size="sm" variant="primary" onClick={onDeliver}>
              Entregar y cobrar
            </Button>
            <Button size="sm" variant="danger" onClick={onCancel}>
              Cancelar
            </Button>
          </>
        )}
        {order.status === "delivered" && (
          <span className="text-xs text-muted">Entregado {order.delivered_at ? dateTime(order.delivered_at) : ""}</span>
        )}
        {order.status === "cancelled" && (
          <span className="text-xs text-danger">
            Cancelado {order.cancelled_at ? dateTime(order.cancelled_at) : ""}: {order.cancel_reason}
          </span>
        )}
      </div>
    </Card>
  );
}

function Amount({ label, cents, className }: { label: string; cents: number; className: string }) {
  return (
    <div>
      <div className="text-[10px] text-muted">{label}</div>
      <div className={`font-semibold ${className}`}>{money(cents)}</div>
    </div>
  );
}
