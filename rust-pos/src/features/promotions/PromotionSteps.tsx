import { Check } from "lucide-react";
import type { Customer } from "../../bindings";
import { Field, Input, Select } from "../../components/ui";
import { money } from "../../lib/format";
import type { PromoType, PromotionForm } from "./usePromotionForm";

const TYPES: { id: PromoType; title: string; hint: string }[] = [
  { id: "2x1", title: "2×1 (Lleva 2, Paga 1)", hint: "Aplica una pieza sin costo por cada par de piezas compradas." },
  { id: "3x2", title: "3×2 (Lleva 3, Paga 2)", hint: "Una pieza de cortesía por cada tercia de productos del mismo precio." },
  { id: "mayoreo", title: "Mayoreo por volumen", hint: "Precio unitario especial a partir de cierta cantidad de piezas (ej. 12)." },
  { id: "precio_cliente", title: "Precio especial de cliente", hint: "Tarifa preferencial asignada a un cliente específico registrado." },
];

/** Paso 1: qué tipo de beneficio se activa. */
export function StepType({ form }: { form: PromotionForm }) {
  return (
    <div className="space-y-3">
      <p className="text-xs text-muted">Seleccione el tipo de beneficio comercial que desea activar:</p>
      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2" role="radiogroup" aria-label="Tipo de promoción">
        {TYPES.map((t) => {
          const selected = form.promoType === t.id;
          return (
            <button
              key={t.id}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => form.selectType(t.id)}
              className={`flex min-h-12 flex-col items-start rounded-xl border p-3.5 text-left transition-colors ${
                selected ? "border-lime/50 bg-lime/10 text-paper" : "border-control-line bg-surface text-paper hover:border-lime/30"
              }`}
            >
              <div className="text-sm font-bold">{t.title}</div>
              <div className="mt-1 text-xs text-muted">{t.hint}</div>
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Paso 2: a qué productos (y, en precio de cliente, a quién) aplica. */
export function StepProducts({ form, customers }: { form: PromotionForm; customers: Customer[] }) {
  return (
    <div className="space-y-3">
      {form.promoType === "precio_cliente" && (
        <Field label="Cliente beneficiado">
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

      <Field label={`Productos alcanzados (${form.selectedProductIds.length} seleccionados)`}>
        <Input
          value={form.productQuery}
          onChange={(e) => form.setProductQuery(e.target.value)}
          placeholder="Buscar por nombre o código…"
          data-enter="none"
          className="mb-2"
        />
      </Field>
      <div className="max-h-56 space-y-1.5 overflow-y-auto rounded-xl border border-line p-2">
        {form.filteredProducts.map((p) => {
          const checked = form.selectedProductIds.includes(p.id);
          return (
            <button
              key={p.id}
              type="button"
              role="checkbox"
              aria-checked={checked}
              onClick={() => form.toggleProduct(p.id)}
              className={`flex min-h-10 w-full items-center justify-between rounded-lg p-2 text-left text-xs transition-colors ${
                checked ? "bg-lime/10 text-paper" : "text-paper hover:bg-card"
              }`}
            >
              <div>
                <div className="font-semibold">{p.name}</div>
                <div className="text-xs text-muted">
                  {p.barcode} · {money(p.price_cents)}
                </div>
              </div>
              <div
                className={`grid h-5 w-5 place-items-center rounded border ${
                  checked ? "border-lime bg-lime text-ink" : "border-line bg-card"
                }`}
              >
                {checked && <Check size={12} strokeWidth={3} />}
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Paso 3: los valores del descuento según el tipo. */
export function StepValues({ form }: { form: PromotionForm }) {
  if (form.promoType === "mayoreo") {
    return (
      <div className="space-y-3">
        <Field label="Cantidad mínima de piezas para mayoreo">
          <Input
            type="number"
            min={2}
            value={form.minWholesalePieces}
            onChange={(e) => form.setMinWholesalePieces(parseInt(e.target.value, 10) || 2)}
          />
        </Field>
        <Field label="Precio unitario de mayoreo ($)">
          <Input
            inputMode="decimal"
            placeholder="0.00"
            value={form.wholesalePriceStr}
            onChange={(e) => form.setWholesalePriceStr(e.target.value)}
          />
        </Field>
      </div>
    );
  }
  if (form.promoType === "precio_cliente") {
    return (
      <Field label="Precio unitario especial para este cliente ($)">
        <Input
          inputMode="decimal"
          placeholder="0.00"
          value={form.specialPriceStr}
          onChange={(e) => form.setSpecialPriceStr(e.target.value)}
        />
      </Field>
    );
  }
  return (
    <div className="grid grid-cols-2 gap-3">
      <Field label="Lleva (N piezas)">
        <Input type="number" min={2} value={form.buyQty} onChange={(e) => form.setBuyQty(parseInt(e.target.value, 10) || 2)} />
      </Field>
      <Field label="Paga (M piezas)">
        <Input type="number" min={1} value={form.payQty} onChange={(e) => form.setPayQty(parseInt(e.target.value, 10) || 1)} />
      </Field>
    </div>
  );
}

/** Paso 4: vigencia, nombre público y resumen antes de guardar. */
export function StepConfirm({ form, customers }: { form: PromotionForm; customers: Customer[] }) {
  const count = form.selectedProductIds.length;
  const customer = customers.find((c) => c.id === form.selectedCustomerId)?.name;
  return (
    <div className="space-y-3">
      <Field label="Nombre público de la promoción">
        <Input value={form.name} onChange={(e) => form.setName(e.target.value)} />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Fecha de inicio" hint="Opcional">
          <Input type="date" value={form.startDate} onChange={(e) => form.setStartDate(e.target.value)} />
        </Field>
        <Field label="Fecha de fin" hint="Opcional">
          <Input type="date" value={form.endDate} onChange={(e) => form.setEndDate(e.target.value)} />
        </Field>
      </div>
      <div className="space-y-1.5 rounded-xl border border-line bg-card p-3 text-xs">
        <div className="font-semibold text-paper">Resumen de la promoción</div>
        <div className="text-muted">
          Nombre: <span className="font-medium text-paper">{form.name}</span>
        </div>
        <div className="text-muted">
          Productos alcanzados:{" "}
          <span className="font-medium text-paper">{count === 1 ? "1 producto" : `${count} productos`}</span>
        </div>
        {form.promoType === "mayoreo" && (
          <div className="text-muted">
            Condición: desde {form.minWholesalePieces} piezas a ${form.wholesalePriceStr || "0.00"} c/u
          </div>
        )}
        {form.promoType === "precio_cliente" && (
          <div className="text-muted">
            Cliente: {customer ?? "sin elegir"} · Precio: ${form.specialPriceStr || "0.00"}
          </div>
        )}
      </div>
    </div>
  );
}
