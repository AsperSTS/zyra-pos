import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import type { Customer, Product } from "../../bindings";
import { Button, Modal } from "../../components/ui";
import { StepConfirm, StepProducts, StepType, StepValues } from "./PromotionSteps";
import { usePromotionForm } from "./usePromotionForm";

const STEP_TITLES = ["Tipo de promoción", "Productos y alcance", "Valores del descuento", "Vigencia y confirmación"];

export function NewPromotionModal({
  open,
  products,
  customers,
  onClose,
  onCreated,
}: {
  open: boolean;
  products: Product[];
  customers: Customer[];
  onClose: () => void;
  onCreated: () => Promise<void>;
}) {
  const form = usePromotionForm({ products, onCreated, onClose });
  const { step, submitting } = form;

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Nueva promoción"
      subtitle={`Paso ${step} de 4: ${STEP_TITLES[step - 1]}`}
      footer={
        <div className="flex items-center justify-between gap-3">
          {step > 1 ? (
            <Button variant="secondary" onClick={form.back} disabled={submitting}>
              <ArrowLeft size={16} /> Volver
            </Button>
          ) : (
            <Button variant="ghost" onClick={onClose} disabled={submitting}>
              Cancelar
            </Button>
          )}
          {step < 4 ? (
            <Button variant="primary" onClick={form.next}>
              Siguiente <ArrowRight size={16} />
            </Button>
          ) : (
            <Button variant="primary" onClick={() => void form.submit()} disabled={submitting}>
              <Check size={16} /> {submitting ? "Guardando…" : "Confirmar y guardar"}
            </Button>
          )}
        </div>
      }
    >
      <div className="space-y-4">
        {step === 1 && <StepType form={form} />}
        {step === 2 && <StepProducts form={form} customers={customers} />}
        {step === 3 && <StepValues form={form} />}
        {step === 4 && <StepConfirm form={form} customers={customers} />}
      </div>
    </Modal>
  );
}
