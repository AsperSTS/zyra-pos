import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import type { PromotionItem } from "../../api";
import type { Customer, Product } from "../../bindings";
import { Button, Modal } from "../../components/ui";
import { StepConfirm, StepProducts, StepType, StepValues } from "./PromotionSteps";
import { usePromotionForm } from "./usePromotionForm";

const STEP_TITLES = ["Tipo de promoción", "Productos", "Valores", "Vigencia y resumen"];

export function NewPromotionModal({
  open,
  products,
  customers,
  initial,
  onClose,
  onCreated,
}: {
  open: boolean;
  products: Product[];
  customers: Customer[];
  initial?: PromotionItem | null;
  onClose: () => void;
  onCreated: () => Promise<void>;
}) {
  const form = usePromotionForm({ products, initial, onCreated, onClose });
  const { step, submitting } = form;

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={initial ? "Editar promoción" : "Nueva promoción"}
      subtitle={`Paso ${step} de 4: ${STEP_TITLES[step - 1]}`}
      footer={
        <div className="flex items-center justify-between gap-3">
          {step > 1 ? (
            <Button variant="secondary" className="h-11 px-4" onClick={form.back} disabled={submitting}>
              <ArrowLeft size={16} /> Volver
            </Button>
          ) : (
            <Button variant="secondary" className="h-11 px-4" onClick={onClose} disabled={submitting}>
              Cancelar
            </Button>
          )}
          {step < 4 ? (
            <Button variant="primary" className="h-11 px-5" onClick={form.next}>
              Siguiente <ArrowRight size={16} />
            </Button>
          ) : (
            <Button variant="primary" className="h-11 px-5" onClick={() => void form.submit()} disabled={submitting}>
              <Check size={16} /> {submitting ? "Guardando…" : "Guardar promoción"}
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
