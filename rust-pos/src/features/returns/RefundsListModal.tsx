import { useEffect, useState } from "react";
import { api, type RefundRow } from "../../api";
import { dateTime, money, paymentLabel } from "../../lib/format";
import { Button, Modal, Spinner } from "../../components/ui";

interface RefundsListModalProps {
  open: boolean;
  onClose: () => void;
}

export function RefundsListModal({ open, onClose }: RefundsListModalProps) {
  const [refunds, setRefunds] = useState<RefundRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setLoading(true);
    setError("");
    api.listRefunds(50)
      .then((data) => setRefunds(data))
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, [open]);

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Historial de devoluciones"
      subtitle="Devoluciones y reembolsos registrados en el sistema"
      footer={
        <Button variant="secondary" className="w-full" onClick={onClose}>
          Cerrar
        </Button>
      }
    >
      <div className="space-y-3">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {loading ? (
          <div className="py-8 text-center"><Spinner /></div>
        ) : refunds.length === 0 ? (
          <div className="rounded-xl border border-line p-6 text-center text-xs text-muted">
            No hay devoluciones registradas.
          </div>
        ) : (
          <div className="space-y-2">
            {refunds.map((ref, idx) => (
              <div key={ref.refundId || idx} className="rounded-xl border border-line bg-card p-3 text-xs">
                <div className="flex items-start justify-between">
                  <div>
                    <span className="font-semibold text-paper">Ticket {ref.folio || ref.saleId}</span>
                    <div className="mt-0.5 text-[11px] text-muted">
                      {dateTime(ref.createdAt)} · {ref.note || "Devolución"}
                    </div>
                  </div>
                  <div className="text-right">
                    <div className="font-bold text-danger tabular-nums">
                      -{money(ref.amountCents)}
                    </div>
                    <div className="text-[10px] text-muted uppercase">
                      {paymentLabel(ref.method || "efectivo")}
                    </div>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </Modal>
  );
}
