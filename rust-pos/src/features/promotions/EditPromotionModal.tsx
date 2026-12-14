import { useState } from "react";
import { Check, Search } from "lucide-react";
import type { PromotionItem } from "../../api";
import type { Customer, Product } from "../../bindings";
import { DatePicker, addDaysIso } from "../../components/DatePicker";
import { Button, Field, Input, Modal, Select, cn } from "../../components/ui";
import { money } from "../../lib/format";
import { StepValues } from "./PromotionSteps";
import { stepProblem, usePromotionForm } from "./usePromotionForm";

const QUICK_DURATIONS = [
  { label: "Sin límite", days: 0 },
  { label: "1 semana", days: 7 },
  { label: "15 días", days: 15 },
  { label: "1 mes", days: 30 },
] as const;

export function EditPromotionModal({
  open,
  promo,
  products,
  customers,
  onClose,
  onSaved,
}: {
  open: boolean;
  promo: PromotionItem;
  products: Product[];
  customers: Customer[];
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const form = usePromotionForm({ products, initial: promo, onCreated: onSaved, onClose });
  const [error, setError] = useState("");
  const count = form.selectedProductIds.length;

  const handleSave = async () => {
    if (!form.name.trim()) {
      setError("El nombre de la promoción es obligatorio.");
      return;
    }
    const p2 = stepProblem(2, {
      promoType: form.promoType,
      name: form.name,
      selectedProductIds: form.selectedProductIds,
      selectedCustomerId: form.selectedCustomerId,
      buyQty: form.buyQty,
      payQty: form.payQty,
      minWholesalePieces: form.minWholesalePieces,
      wholesalePriceStr: form.wholesalePriceStr,
      specialPriceStr: form.specialPriceStr,
      startDate: form.startDate,
      endDate: form.endDate,
    });
    if (p2) {
      setError(p2);
      return;
    }
    const p3 = stepProblem(3, {
      promoType: form.promoType,
      name: form.name,
      selectedProductIds: form.selectedProductIds,
      selectedCustomerId: form.selectedCustomerId,
      buyQty: form.buyQty,
      payQty: form.payQty,
      minWholesalePieces: form.minWholesalePieces,
      wholesalePriceStr: form.wholesalePriceStr,
      specialPriceStr: form.specialPriceStr,
      startDate: form.startDate,
      endDate: form.endDate,
    });
    if (p3) {
      setError(p3);
      return;
    }
    setError("");
    await form.submit();
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Editar promoción"
      subtitle={promo.name}
      footer={
        <div className="grid grid-cols-2 gap-3">
          <Button variant="secondary" className="h-11" onClick={onClose} disabled={form.submitting}>
            Cancelar
          </Button>
          <Button className="h-11" onClick={() => void handleSave()} disabled={form.submitting}>
            {form.submitting ? "Guardando…" : "Guardar cambios"}
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        {error && (
          <div role="alert" className="rounded-xl border border-danger/30 bg-danger/10 px-4 py-2.5 text-xs text-danger">
            {error}
          </div>
        )}

        <Field label="Nombre">
          <Input value={form.name} onChange={(e) => form.setName(e.target.value)} />
        </Field>

        <StepValues form={form} />

        {form.promoType === "precio_cliente" && (
          <Field label="Cliente">
            <Select value={form.selectedCustomerId} onChange={(e) => form.setSelectedCustomerId(e.target.value)}>
              <option value="">Seleccione un cliente…</option>
              {customers.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} {c.phone ? `(${c.phone})` : ""}
                </option>
              ))}
            </Select>
          </Field>
        )}

        <div className="space-y-2">
          <div className="text-xs font-semibold uppercase tracking-wider text-muted">Vigencia</div>
          <div className="grid grid-cols-4 gap-2">
            {QUICK_DURATIONS.map((opt) => {
              const targetIso = opt.days === 0 ? "" : addDaysIso(opt.days);
              const selected = form.endDate === targetIso;
              return (
                <button
                  key={opt.label}
                  type="button"
                  aria-pressed={selected}
                  onClick={() => {
                    form.setStartDate("");
                    form.setEndDate(targetIso);
                  }}
                  className={cn(
                    "inline-flex h-9 items-center justify-center rounded-lg border px-2 text-xs font-semibold transition-colors",
                    selected
                      ? "border-paper bg-paper text-surface"
                      : "border-control-line bg-surface text-paper hover:bg-line-soft",
                  )}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
          <DatePicker
            value={form.endDate}
            onChange={(iso) => {
              form.setStartDate("");
              form.setEndDate(iso);
            }}
            placeholder="O elegir fecha de fin"
            aria-label="Fecha de fin"
          />
        </div>

        <div className="space-y-2">
          <div className="flex items-baseline justify-between">
            <span className="text-xs font-semibold uppercase tracking-wider text-muted">Productos</span>
            <span className="text-xs tabular-nums text-muted">
              {count === 1 ? "1 seleccionado" : `${count} seleccionados`}
            </span>
          </div>
          <div className="relative">
            <Search size={15} className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-muted" />
            <Input
              value={form.productQuery}
              onChange={(e) => form.setProductQuery(e.target.value)}
              placeholder="Buscar producto…"
              aria-label="Buscar producto"
              data-enter="none"
              className="pl-9"
            />
          </div>
          <div className="max-h-40 divide-y divide-line-soft overflow-y-auto rounded-xl border border-line bg-surface">
            {form.filteredProducts.map((p) => {
              const checked = form.selectedProductIds.includes(p.id);
              return (
                <button
                  key={p.id}
                  type="button"
                  role="checkbox"
                  aria-checked={checked}
                  onClick={() => form.toggleProduct(p.id)}
                  className={cn(
                    "flex min-h-10 w-full items-center justify-between gap-3 px-3.5 py-2 text-left transition-colors",
                    checked ? "bg-ink/50 text-paper" : "text-paper hover:bg-ink/30",
                  )}
                >
                  <div className="min-w-0">
                    <div className="truncate text-xs font-semibold">{p.name}</div>
                    <div className="font-mono text-xs tabular-nums text-muted">{money(p.price_cents)}</div>
                  </div>
                  <div
                    className={cn(
                      "grid h-5 w-5 shrink-0 place-items-center rounded border transition-colors",
                      checked ? "border-lime bg-lime text-ink" : "border-control-line bg-surface",
                    )}
                  >
                    {checked && <Check size={12} strokeWidth={3} />}
                  </div>
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </Modal>
  );
}
