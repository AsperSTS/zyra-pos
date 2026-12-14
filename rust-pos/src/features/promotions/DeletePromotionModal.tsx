import { useState } from "react";
import { Trash2 } from "lucide-react";
import { api, type PromotionItem } from "../../api";
import { Button, Modal, useToast } from "../../components/ui";

export function DeletePromotionModal({
  open,
  promo,
  onClose,
  onDeleted,
}: {
  open: boolean;
  promo: PromotionItem | null;
  onClose: () => void;
  onDeleted: () => Promise<void>;
}) {
  const toast = useToast();
  const [submitting, setSubmitting] = useState(false);

  if (!promo) return null;

  const handleDelete = async () => {
    setSubmitting(true);
    try {
      await api.deletePromotion(promo.id);
      toast("Promoción eliminada", "success");
      await onDeleted();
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
      title="Eliminar promoción"
      subtitle={promo.name}
      footer={
        <div className="grid grid-cols-2 gap-3">
          <Button variant="secondary" className="h-11" onClick={onClose} disabled={submitting}>
            Cancelar
          </Button>
          <Button variant="danger" className="h-11" onClick={() => void handleDelete()} disabled={submitting}>
            <Trash2 size={16} /> {submitting ? "Eliminando…" : "Eliminar"}
          </Button>
        </div>
      }
    >
      <p className="text-sm text-muted">
        La promoción dejará de aplicarse y ya no aparecerá en esta lista.
      </p>
    </Modal>
  );
}
