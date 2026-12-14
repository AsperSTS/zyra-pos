import { Check, Search } from "lucide-react";
import type { Customer } from "../../bindings";
import { Field, Input, Select, cn } from "../../components/ui";
import { money } from "../../lib/format";
import { DatePicker, addDaysIso, formatDisplayDate } from "../../components/DatePicker";
import type { PromoType, PromotionForm } from "./usePromotionForm";

const TYPES: { id: PromoType; title: string; hint: string }[] = [
  { id: "2x1", title: "2×1", hint: "Lleva 2, paga 1." },
  { id: "3x2", title: "3×2", hint: "Lleva 3, paga 2." },
  { id: "mayoreo", title: "Mayoreo", hint: "Precio especial por volumen." },
  { id: "precio_cliente", title: "Precio de cliente", hint: "Tarifa fija para un cliente." },
];

/** Paso 1: qué tipo de beneficio se activa. */
export function StepType({ form }: { form: PromotionForm }) {
  return (
    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2" role="radiogroup" aria-label="Tipo de promoción">
      {TYPES.map((t) => {
        const selected = form.promoType === t.id;
        return (
          <button
            key={t.id}
            type="button"
            role="radio"
            aria-checked={selected}
            onClick={() => form.selectType(t.id)}
            className={cn(
              "flex min-h-20 flex-col items-start justify-center rounded-xl border p-4 text-left transition-colors",
              selected
                ? "border-paper bg-ink/60 text-paper"
                : "border-control-line bg-surface text-paper hover:border-muted",
            )}
          >
            <div className="text-sm font-bold">{t.title}</div>
            <div className="mt-1 text-xs text-muted">{t.hint}</div>
          </button>
        );
      })}
    </div>
  );
}

/** Paso 2: a qué productos (y, en precio de cliente, a quién) aplica. */
export function StepProducts({ form, customers }: { form: PromotionForm; customers: Customer[] }) {
  const count = form.selectedProductIds.length;
  return (
    <div className="space-y-4">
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

      <div className="space-y-2.5">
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
            placeholder="Buscar por nombre o código…"
            aria-label="Buscar producto"
            data-enter="none"
            className="pl-9"
          />
        </div>

        <div className="max-h-56 divide-y divide-line-soft overflow-y-auto rounded-xl border border-line bg-surface">
          {form.filteredProducts.length === 0 ? (
            <div className="px-4 py-6 text-center text-xs text-muted">Sin coincidencias</div>
          ) : (
            form.filteredProducts.map((p) => {
              const checked = form.selectedProductIds.includes(p.id);
              return (
                <button
                  key={p.id}
                  type="button"
                  role="checkbox"
                  aria-checked={checked}
                  onClick={() => form.toggleProduct(p.id)}
                  className={cn(
                    "flex min-h-12 w-full items-center justify-between gap-3 px-4 py-2.5 text-left transition-colors",
                    checked ? "bg-ink/50 text-paper" : "text-paper hover:bg-ink/30",
                  )}
                >
                  <div className="min-w-0">
                    <div className="truncate text-sm font-semibold">{p.name}</div>
                    <div className="mt-0.5 font-mono text-xs tabular-nums text-muted">
                      {p.barcode || p.internal_code || "Sin código"} · {money(p.price_cents)}
                    </div>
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
            })
          )}
        </div>
      </div>
    </div>
  );
}

/** Paso 3: los valores del descuento según el tipo. */
export function StepValues({ form }: { form: PromotionForm }) {
  if (form.promoType === "mayoreo") {
    return (
      <div className="grid grid-cols-2 gap-3">
        <Field label="Piezas mínimas">
          <Input
            type="number"
            min={2}
            value={form.minWholesalePieces}
            onChange={(e) => form.setMinWholesalePieces(parseInt(e.target.value, 10) || 2)}
            className="tabular-nums"
          />
        </Field>
        <Field label="Precio de mayoreo ($)">
          <Input
            inputMode="decimal"
            placeholder="0.00"
            value={form.wholesalePriceStr}
            onChange={(e) => form.setWholesalePriceStr(e.target.value)}
            className="tabular-nums"
          />
        </Field>
      </div>
    );
  }
  if (form.promoType === "precio_cliente") {
    return (
      <Field label="Precio especial ($)">
        <Input
          inputMode="decimal"
          placeholder="0.00"
          value={form.specialPriceStr}
          onChange={(e) => form.setSpecialPriceStr(e.target.value)}
          className="tabular-nums"
        />
      </Field>
    );
  }
  return (
    <div className="grid grid-cols-2 gap-3">
      <Field label="Cantidad que lleva">
        <Input
          type="number"
          min={2}
          value={form.buyQty}
          onChange={(e) => form.setBuyQty(parseInt(e.target.value, 10) || 2)}
          className="tabular-nums"
        />
      </Field>
      <Field label="Cantidad que paga">
        <Input
          type="number"
          min={1}
          value={form.payQty}
          onChange={(e) => form.setPayQty(parseInt(e.target.value, 10) || 1)}
          className="tabular-nums"
        />
      </Field>
    </div>
  );
}

const QUICK_DURATIONS = [
  { label: "Sin límite", days: 0 },
  { label: "1 semana", days: 7 },
  { label: "15 días", days: 15 },
  { label: "1 mes", days: 30 },
] as const;

/** Paso 4: vigencia, nombre y resumen antes de guardar. */
export function StepConfirm({ form, customers }: { form: PromotionForm; customers: Customer[] }) {
  const count = form.selectedProductIds.length;
  const customer = customers.find((c) => c.id === form.selectedCustomerId)?.name;
  return (
    <div className="space-y-4">
      <Field label="Nombre de la promoción">
        <Input value={form.name} onChange={(e) => form.setName(e.target.value)} />
      </Field>

      <div className="space-y-2.5">
        <div className="text-xs font-semibold uppercase tracking-wider text-muted">
          Vigencia (inicia hoy)
        </div>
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
                  "inline-flex h-10 items-center justify-center rounded-lg border px-2 text-xs font-semibold transition-colors",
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
          placeholder="O elegir fecha de fin en calendario"
          aria-label="Fecha de fin"
        />
      </div>

      <div className="rounded-xl border border-line bg-ink/40 p-4 text-xs">
        <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Resumen</div>
        <div className="divide-y divide-line-soft">
          <div className="flex justify-between py-1.5">
            <span className="text-muted">Nombre</span>
            <span className="font-semibold text-paper">{form.name}</span>
          </div>
          <div className="flex justify-between py-1.5">
            <span className="text-muted">Productos</span>
            <span className="font-semibold tabular-nums text-paper">
              {count === 1 ? "1 producto" : `${count} productos`}
            </span>
          </div>
          <div className="flex justify-between py-1.5">
            <span className="text-muted">Vigencia</span>
            <span className="font-semibold tabular-nums text-paper">
              {form.endDate ? `Hasta ${formatDisplayDate(form.endDate)}` : "Sin límite"}
            </span>
          </div>
          {form.promoType === "mayoreo" && (
            <div className="flex justify-between pt-1.5">
              <span className="text-muted">Regla</span>
              <span className="font-semibold tabular-nums text-paper">
                Desde {form.minWholesalePieces} pzas a ${form.wholesalePriceStr || "0.00"}
              </span>
            </div>
          )}
          {form.promoType === "precio_cliente" && (
            <div className="flex justify-between pt-1.5">
              <span className="text-muted">Cliente</span>
              <span className="font-semibold text-paper">
                {customer ?? "Sin elegir"} · ${form.specialPriceStr || "0.00"}
              </span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
