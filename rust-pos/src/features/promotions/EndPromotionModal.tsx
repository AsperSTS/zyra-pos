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
      title="Finalizar promoción"
      subtitle={promo.name}
      footer={
        <div className="grid grid-cols-2 gap-3">
          <Button variant="secondary" className="h-11" onClick={onClose} disabled={submitting}>
            Cancelar
          </Button>
          <Button variant="danger" className="h-11" onClick={handleEnd} disabled={submitting}>
            <Check size={16} /> Finalizar promoción
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        <div className="flex items-start gap-3 rounded-xl border border-warn/30 bg-warn/10 p-3.5 text-xs text-warn">
          <AlertTriangle size={18} className="mt-0.5 shrink-0 text-warn" />
          <div>
            La promoción se desactivará de inmediato y dejará de aplicarse en caja.
          </div>
        </div>

        <div>
          <label className="mb-1.5 block text-xs font-semibold uppercase tracking-wider text-muted">
            Motivo
          </label>
          <Input
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            placeholder="Opcional"
          />
        </div>
      </div>
    </Modal>
  );
}
