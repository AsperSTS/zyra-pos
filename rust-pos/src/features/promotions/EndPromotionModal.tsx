import { useState } from "react";
import { AlertTriangle, Check } from "lucide-react";
import { api, type PromotionItem } from "../../api";
import { Button, Input, Modal, useToast } from "../../components/ui";

export function EndPromotionModal({
  open,
  promo,
  onClose,
  onEnded,
}: {
  open: boolean;
  promo: PromotionItem | null;
  onClose: () => void;
  onEnded: () => Promise<void>;
}) {
  const toast = useToast();
  const [reason, setReason] = useState("");
  const [submitting, setSubmitting] = useState(false);

  if (!promo) return null;

  const handleEnd = async () => {
    setSubmitting(true);
    try {
      await api.endPromotion({
        promoId: promo.id,
        reason: reason.trim() || null,
      });
      toast("Promoción finalizada con éxito", "success");
      await onEnded();
      onClose();
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Finalizar Promoción"
      subtitle={promo.name}
      footer={
        <div className="flex items-center justify-end gap-2.5">
          <Button variant="ghost" onClick={onClose} disabled={submitting}>
            Volver
          </Button>
          <Button variant="danger" onClick={handleEnd} disabled={submitting}>
            <Check size={16} /> Confirmar Finalización
          </Button>
        </div>
      }
    >
      <div className="space-y-3.5">
        <div className="flex items-start gap-3 rounded-xl border border-warn/30 bg-warn/10 p-3 text-xs text-warn">
          <AlertTriangle size={18} className="mt-0.5 shrink-0 text-warn" />
          <div>
            Esta acción desactivará la promoción inmediatamente. Ningún carrito o cotización posterior
            aplicará este descuento de forma automática.
          </div>
        </div>

        <div>
          <label className="mb-1 block text-xs font-semibold text-neutral-700">
            Motivo de finalización (opcional):
          </label>
          <Input
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            placeholder="Ej. Fin de temporada, agotamiento de existencias..."
          />
        </div>
      </div>
    </Modal>
  );
}
