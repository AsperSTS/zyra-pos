import { useState } from "react";
import { Copy, DollarSign, MessageCircle, Plus, Printer, RotateCcw, Share2, XCircle } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api } from "../../api";
import { dateTime, money, paymentLabel, qty } from "../../lib/format";
import type { Customer, SaleDetail } from "../../bindings";
import { RefundModal } from "../returns";
import { Button, Modal, useToast } from "../../components/ui";

export function Receipt({
  open,
  sale,
  customers,
  onClose,
  onNewSale,
  onCancel,
  businessName = "Zyra",
  footer = "¡Gracias por su compra!",
}: {
  open: boolean;
  /** Nombre del negocio y pie del ticket, los mismos que usa el ticket impreso. */
  businessName?: string;
  footer?: string;
  sale: SaleDetail | null;
  customers: Customer[];
  onClose: () => void;
  onNewSale: () => void;
  onCancel?: () => void;
}) {
  const notify = useToast();
  const [refundOpen, setRefundOpen] = useState(false);

  if (!sale) return null;

  const customer = customers.find((item) => item.id === sale.customer_id);

  const text = () => {
    const lines = [
      businessName,
      `Ticket ${sale.folio}`,
      dateTime(sale.created_at),
      "------------------------------",
      ...sale.items.map((item) => {
        const promo = item.promo_name ? ` (Promoción: ${item.promo_name})` : "";
        return `${qty(item.qty_milli)} x ${item.name}${promo}  ${money(item.subtotal_cents)}`;
      }),
      "------------------------------",
      `Total: ${money(sale.total_cents)}`,
      `Pago: ${paymentLabel(sale.payment_method)}`,
    ];
    if ((sale.payments ?? []).length > 1) {
      for (const p of sale.payments ?? []) lines.push(`  ${paymentLabel(p.method)}: ${money(p.amount_cents)}`);
      if (sale.change_cents > 0) lines.push(`Cambio: ${money(sale.change_cents)}`);
    }
    if (sale.payment_method === "efectivo") {
      lines.push(`Recibido: ${money(sale.paid_cents)}`);
      lines.push(`Cambio: ${money(sale.change_cents)}`);
    }
    if (customer) lines.push(`Cliente: ${customer.name}`);
    lines.push("", footer);
    return lines.join("\n");
  };

  const share = async () => {
    const body = text();
    if (navigator.share) {
      try {
        await navigator.share({ title: `Ticket ${sale.folio}`, text: body });
        return;
      } catch {
        // El usuario canceló o el WebView no lo soporta: seguimos con copiar.
      }
    }
    await navigator.clipboard.writeText(body);
    notify("Ticket copiado al portapapeles", "info");
  };

  const whatsapp = async () => {
    const url = `https://wa.me/?text=${encodeURIComponent(text())}`;
    try {
      await openUrl(url);
    } catch {
      await navigator.clipboard.writeText(text());
      notify("No se pudo abrir WhatsApp. Ticket copiado.", "error");
    }
  };

  const print = async () => {
    try {
      const res = await api.printSaleTicket(sale.id);
      if (res.success) {
        notify(res.message, "info");
        return;
      }
      const result = await api.printTicket();
      if (result === "no-disponible") {
        notify("En el teléfono comparte el ticket por WhatsApp o AirDrop.", "info");
      }
    } catch {
      // Respaldo si la ruta nativa falla: el diálogo del WebView.
      window.print?.();
    }
  };

  const openDrawer = async () => {
    try {
      const res = await api.openCashDrawer();
      notify(res.message, res.success ? "success" : "info");
    } catch (err) {
      notify(err instanceof Error ? err.message : "Error abriendo cajón", "error");
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={
        sale.status === "cancelada"
          ? "Ticket cancelado"
          : sale.payment_method === "fiado"
            ? "Venta a fiado registrada"
            : "Venta cobrada"
      }
      subtitle={`${sale.folio} · ${money(sale.total_cents)}`}
      footer={
        <div className="space-y-2">
          <div className="grid grid-cols-2 gap-2">
            <Button variant="secondary" size="md" onClick={share}>
              <Share2 size={16} /> Compartir
            </Button>
            <Button variant="secondary" size="md" onClick={whatsapp}>
              <MessageCircle size={16} /> WhatsApp
            </Button>
            <Button variant="secondary" size="md" onClick={print}>
              <Printer size={16} /> Imprimir
            </Button>
            <Button variant="secondary" size="md" onClick={openDrawer}>
              <DollarSign size={16} /> Abrir cajón
            </Button>
            {sale.status !== "cancelada" && (
              <Button variant="secondary" size="md" onClick={() => setRefundOpen(true)}>
                <RotateCcw size={16} /> Devolución
              </Button>
            )}
          </div>
          <div className="flex gap-2">
            {onCancel && sale.status !== "cancelada" && (
              <Button variant="danger" size="md" className="flex-1" onClick={onCancel}>
                <XCircle size={16} /> Cancelar
              </Button>
            )}
            <Button
              size="md"
              className="flex-1"
              onClick={() => {
                onNewSale();
                onClose();
              }}
            >
              <Plus size={16} /> Nueva venta
            </Button>
          </div>
        </div>
      }
    >
      <div className="receipt-print mx-auto max-w-sm rounded-2xl bg-white p-5 font-mono text-[12px] leading-relaxed text-black">
        <div className="text-center">
          <div className="text-lg font-bold uppercase tracking-[0.2em]">{businessName}</div>
          <div className="text-[10px] uppercase tracking-widest text-neutral-500">
            Punto de venta
          </div>
        </div>
        <div className="my-3 border-t border-dashed border-neutral-300" />
        <div className="flex justify-between">
          <span>Ticket</span>
          <span className="font-bold">{sale.folio}</span>
        </div>
        <div className="flex justify-between text-neutral-500">
          <span>Fecha</span>
          <span>{dateTime(sale.created_at)}</span>
        </div>
        {customer && (
          <div className="flex justify-between text-neutral-500">
            <span>Cliente</span>
            <span>{customer.name}</span>
          </div>
        )}
        <div className="my-3 border-t border-dashed border-neutral-300" />
        <div className="space-y-1.5">
          {sale.items.map((item) => (
            <div key={item.id}>
              <div className="flex justify-between gap-2">
                <span className="font-semibold">
                  {qty(item.qty_milli)} × {item.name}
                </span>
                <span className="shrink-0">{money(item.subtotal_cents)}</span>
              </div>
              {item.promo_name && (
                <div className="text-[10px] font-medium text-emerald-700">
                  Promoción: {item.promo_name}
                </div>
              )}
              {item.qty_milli > 1000 && (
                <div className="text-[10px] text-neutral-500">
                  {money(item.unit_price_cents)} c/u
                  {item.discount_cents > 0
                    ? ` · desc. ${money(item.discount_cents)}`
                    : ""}
                </div>
              )}
            </div>
          ))}
        </div>
        <div className="my-3 border-t border-dashed border-neutral-300" />
        {sale.status === "cancelada" && (
          <div className="mb-2 rounded border border-red-400 bg-red-50 px-2 py-1 text-center text-[10px] font-bold uppercase tracking-widest text-red-600">
            Cancelado{sale.cancel_reason ? ` · ${sale.cancel_reason}` : ""}
          </div>
        )}
        {sale.discount_cents > 0 && (
          <div className="flex justify-between text-neutral-600">
            <span>Descuento</span>
            <span>-{money(sale.discount_cents)}</span>
          </div>
        )}
        <div className="flex justify-between text-base font-bold">
          <span>TOTAL</span>
          <span>{money(sale.total_cents)}</span>
        </div>
        <div className="mt-1 flex justify-between text-neutral-600">
          <span>Pago</span>
          <span>{paymentLabel(sale.payment_method)}</span>
        </div>
        {/* Con varias formas de pago se desglosa cuánto fue con cada una. */}
        {(sale.payments ?? []).length > 1 &&
          (sale.payments ?? []).map((p, index) => (
            <div key={index} className="flex justify-between text-neutral-600">
              <span className="pl-3">{paymentLabel(p.method)}</span>
              <span>{money(p.amount_cents)}</span>
            </div>
          ))}
        {sale.payment_method === "mixto" && sale.change_cents > 0 && (
          <div className="flex justify-between font-semibold">
            <span>Cambio</span>
            <span>{money(sale.change_cents)}</span>
          </div>
        )}
        {sale.payment_method === "efectivo" && (
          <>
            <div className="flex justify-between text-neutral-600">
              <span>Recibido</span>
              <span>{money(sale.paid_cents)}</span>
            </div>
            <div className="flex justify-between font-semibold">
              <span>Cambio</span>
              <span>{money(sale.change_cents)}</span>
            </div>
          </>
        )}
        <div className="my-3 border-t border-dashed border-neutral-300" />
        <div className="text-center text-[10px] text-neutral-500">
          {footer}
        </div>
      </div>

      <div className="mt-3 flex items-center justify-center gap-1.5 text-[11px] text-muted">
        <Copy size={12} />
        El ticket se arma en este dispositivo. No se sube a ningún servidor.
      </div>

      <RefundModal
        open={refundOpen}
        saleId={sale.id}
        onClose={() => setRefundOpen(false)}
        onSaved={() => {
          setRefundOpen(false);
          onClose();
          onCancel?.();
        }}
      />
    </Modal>
  );
}
