import { useMemo, useState } from "react";
import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import { api, type CreatePromotionInput } from "../../api";
import type { Customer, Product } from "../../bindings";
import { Button, Input, Modal, useToast } from "../../components/ui";
import { money } from "../../lib/format";

type PromoType = "2x1" | "3x2" | "nxm" | "mayoreo" | "precio_cliente";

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
  const toast = useToast();
  const [step, setStep] = useState<1 | 2 | 3 | 4>(1);
  const [submitting, setSubmitting] = useState(false);

  // Form State
  const [promoType, setPromoType] = useState<PromoType>("2x1");
  const [name, setName] = useState("Promoción 2x1");
  const [selectedProductIds, setSelectedProductIds] = useState<string[]>([]);
  const [selectedCustomerId, setSelectedCustomerId] = useState("");
  const [productQuery, setProductQuery] = useState("");

  // Values
  const [buyQty, setBuyQty] = useState(2);
  const [payQty, setPayQty] = useState(1);
  const [minWholesalePieces, setMinWholesalePieces] = useState(12);
  const [wholesalePriceStr, setWholesalePriceStr] = useState("");
  const [specialPriceStr, setSpecialPriceStr] = useState("");

  // Dates
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");

  // Filtered products
  const filteredProducts = useMemo(() => {
    const q = productQuery.trim().toLowerCase();
    if (!q) return products.slice(0, 30);
    return products
      .filter((p) => p.name.toLowerCase().includes(q) || p.barcode.toLowerCase().includes(q))
      .slice(0, 30);
  }, [products, productQuery]);

  const handleSelectType = (type: PromoType) => {
    setPromoType(type);
    if (type === "2x1") {
      setBuyQty(2);
      setPayQty(1);
      setName("Promoción 2x1");
    } else if (type === "3x2") {
      setBuyQty(3);
      setPayQty(2);
      setName("Promoción 3x2");
    } else if (type === "nxm") {
      setBuyQty(4);
      setPayQty(3);
      setName("Promoción N por M");
    } else if (type === "mayoreo") {
      setMinWholesalePieces(12);
      setName("Precio de mayoreo");
    } else if (type === "precio_cliente") {
      setName("Precio especial de cliente");
    }
  };

  const toggleProduct = (id: string) => {
    setSelectedProductIds((prev) =>
      prev.includes(id) ? prev.filter((p) => p !== id) : [...prev, id],
    );
  };

  const handleNext = () => {
    if (step === 1) {
      setStep(2);
      return;
    }
    if (step === 2) {
      if (promoType === "precio_cliente" && !selectedCustomerId) {
        toast("Selecciona un cliente para esta promoción.", "error");
        return;
      }
      if (selectedProductIds.length === 0) {
        toast("Selecciona al menos un producto.", "error");
        return;
      }
      setStep(3);
      return;
    }
    if (step === 3) {
      if (promoType === "mayoreo") {
        const val = parseFloat(wholesalePriceStr);
        if (isNaN(val) || val <= 0) {
          toast("Ingresa un precio de mayoreo válido.", "error");
          return;
        }
      } else if (promoType === "precio_cliente") {
        const val = parseFloat(specialPriceStr);
        if (isNaN(val) || val <= 0) {
          toast("Ingresa un precio especial válido.", "error");
          return;
        }
      } else {
        if (buyQty <= payQty || payQty < 1) {
          toast("La cantidad a llevar debe ser mayor a la cantidad a pagar.", "error");
          return;
        }
      }
      setStep(4);
    }
  };

  const handleBack = () => {
    if (step > 1) setStep((s) => (s - 1) as 1 | 2 | 3 | 4);
  };

  const handleSubmit = async () => {
    if (!name.trim()) {
      toast("El nombre de la promoción es obligatorio.", "error");
      return;
    }

    let kind = "n_por_m";
    let rule_payload: Record<string, unknown> = {};

    if (promoType === "2x1" || promoType === "3x2" || promoType === "nxm") {
      kind = "n_por_m";
      rule_payload = { buy: buyQty, pay: payQty };
    } else if (promoType === "mayoreo") {
      kind = "wholesale";
      const cents = Math.round(parseFloat(wholesalePriceStr) * 100);
      rule_payload = {
        min_qty_milli: minWholesalePieces * 1000,
        wholesale_price_cents: cents,
      };
    } else if (promoType === "precio_cliente") {
      kind = "customer_price";
      const cents = Math.round(parseFloat(specialPriceStr) * 100);
      rule_payload = {
        customer_id: selectedCustomerId,
        special_price_cents: cents,
      };
    }

    const startAt = startDate ? new Date(startDate).getTime() : null;
    const endAt = endDate ? new Date(endDate).getTime() : null;

    const input: CreatePromotionInput = {
      name: name.trim(),
      kind,
      rulePayload: rule_payload,
      startAt,
      endAt,
      productIds: selectedProductIds,
    };

    setSubmitting(true);
    try {
      await api.createPromotion(input);
      toast("Promoción creada correctamente", "success");
      await onCreated();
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
      title="Nueva Promoción"
      subtitle={`Paso ${step} de 4: ${
        step === 1
          ? "Tipo de promoción"
          : step === 2
          ? "Productos y alcance"
          : step === 3
          ? "Valores del descuento"
          : "Vigencia y confirmación"
      }`}
      footer={
        <div className="flex items-center justify-between gap-3">
          {step > 1 ? (
            <Button variant="secondary" onClick={handleBack} disabled={submitting}>
              <ArrowLeft size={16} /> Volver
            </Button>
          ) : (
            <Button variant="ghost" onClick={onClose} disabled={submitting}>
              Cancelar
            </Button>
          )}

          {step < 4 ? (
            <Button variant="primary" onClick={handleNext}>
              Siguiente <ArrowRight size={16} />
            </Button>
          ) : (
            <Button variant="primary" onClick={handleSubmit} disabled={submitting}>
              <Check size={16} /> Confirmar y Guardar
            </Button>
          )}
        </div>
      }
    >
      <div className="space-y-4">
        {/* PASO 1: Elegir tipo */}
        {step === 1 && (
          <div className="space-y-3">
            <p className="text-xs text-neutral-600">
              Selecciona el tipo de beneficio comercial que deseas activar:
            </p>
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <button
                type="button"
                onClick={() => handleSelectType("2x1")}
                className={`flex flex-col items-start rounded-xl border p-3.5 text-left transition-colors min-h-[48px] ${
                  promoType === "2x1"
                    ? "border-neutral-900 bg-neutral-900 text-white"
                    : "border-neutral-200 bg-neutral-50 hover:bg-neutral-100 text-neutral-900"
                }`}
              >
                <div className="font-bold text-sm">2×1 (Lleva 2, Paga 1)</div>
                <div className="text-xs opacity-80 mt-1">
                  Aplica una pieza sin costo por cada par de piezas compradas.
                </div>
              </button>

              <button
                type="button"
                onClick={() => handleSelectType("3x2")}
                className={`flex flex-col items-start rounded-xl border p-3.5 text-left transition-colors min-h-[48px] ${
                  promoType === "3x2"
                    ? "border-neutral-900 bg-neutral-900 text-white"
                    : "border-neutral-200 bg-neutral-50 hover:bg-neutral-100 text-neutral-900"
                }`}
              >
                <div className="font-bold text-sm">3×2 (Lleva 3, Paga 2)</div>
                <div className="text-xs opacity-80 mt-1">
                  Una pieza de cortesía por cada tercia de productos del mismo precio.
                </div>
              </button>

              <button
                type="button"
                onClick={() => handleSelectType("mayoreo")}
                className={`flex flex-col items-start rounded-xl border p-3.5 text-left transition-colors min-h-[48px] ${
                  promoType === "mayoreo"
                    ? "border-neutral-900 bg-neutral-900 text-white"
                    : "border-neutral-200 bg-neutral-50 hover:bg-neutral-100 text-neutral-900"
                }`}
              >
                <div className="font-bold text-sm">Mayoreo por Volumen</div>
                <div className="text-xs opacity-80 mt-1">
                  Precio unitario especial a partir de cierta cantidad de piezas (ej. 12).
                </div>
              </button>

              <button
                type="button"
                onClick={() => handleSelectType("precio_cliente")}
                className={`flex flex-col items-start rounded-xl border p-3.5 text-left transition-colors min-h-[48px] ${
                  promoType === "precio_cliente"
                    ? "border-neutral-900 bg-neutral-900 text-white"
                    : "border-neutral-200 bg-neutral-50 hover:bg-neutral-100 text-neutral-900"
                }`}
              >
                <div className="font-bold text-sm">Precio Especial de Cliente</div>
                <div className="text-xs opacity-80 mt-1">
                  Tarifa preferencial asignada a un cliente específico registrado.
                </div>
              </button>
            </div>
          </div>
        )}

        {/* PASO 2: Elegir producto(s) o cliente */}
        {step === 2 && (
          <div className="space-y-3">
            {promoType === "precio_cliente" && (
              <div>
                <label className="mb-1 block text-xs font-semibold text-neutral-700">
                  Cliente beneficiado:
                </label>
                <select
                  value={selectedCustomerId}
                  onChange={(e) => setSelectedCustomerId(e.target.value)}
                  className="w-full rounded-xl border border-neutral-300 bg-white px-3 py-2.5 text-sm text-neutral-900 focus:border-neutral-900 focus:outline-none min-h-[48px]"
                >
                  <option value="">-- Selecciona un cliente --</option>
                  {customers.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name} {c.phone ? `(${c.phone})` : ""}
                    </option>
                  ))}
                </select>
              </div>
            )}

            <div>
              <label className="mb-1 block text-xs font-semibold text-neutral-700">
                Selecciona los productos alcanzados ({selectedProductIds.length} seleccionados):
              </label>
              <Input
                value={productQuery}
                onChange={(e) => setProductQuery(e.target.value)}
                placeholder="Buscar por nombre o código..."
                className="mb-2"
              />
              <div className="max-h-56 overflow-y-auto space-y-1.5 rounded-xl border border-neutral-200 p-2">
                {filteredProducts.map((p) => {
                  const isChecked = selectedProductIds.includes(p.id);
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => toggleProduct(p.id)}
                      className={`flex w-full items-center justify-between rounded-lg p-2 text-left text-xs transition-colors min-h-[40px] ${
                        isChecked ? "bg-neutral-900 text-white" : "hover:bg-neutral-100 text-neutral-800"
                      }`}
                    >
                      <div>
                        <div className="font-semibold">{p.name}</div>
                        <div className={`text-[10px] ${isChecked ? "text-neutral-300" : "text-neutral-500"}`}>
                          {p.barcode} · {money(p.price_cents)}
                        </div>
                      </div>
                      <div
                        className={`h-5 w-5 rounded border flex items-center justify-center ${
                          isChecked ? "bg-white border-white text-neutral-900" : "border-neutral-400 bg-white"
                        }`}
                      >
                        {isChecked && <Check size={12} strokeWidth={3} />}
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        )}

        {/* PASO 3: Valores */}
        {step === 3 && (
          <div className="space-y-3">
            {promoType === "mayoreo" ? (
              <div className="space-y-3">
                <div>
                  <label className="mb-1 block text-xs font-semibold text-neutral-700">
                    Cantidad mínima de piezas para mayoreo:
                  </label>
                  <Input
                    type="number"
                    min={2}
                    value={minWholesalePieces}
                    onChange={(e) => setMinWholesalePieces(parseInt(e.target.value) || 2)}
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-neutral-700">
                    Precio unitario de mayoreo ($):
                  </label>
                  <Input
                    type="number"
                    step="0.50"
                    placeholder="0.00"
                    value={wholesalePriceStr}
                    onChange={(e) => setWholesalePriceStr(e.target.value)}
                  />
                </div>
              </div>
            ) : promoType === "precio_cliente" ? (
              <div>
                <label className="mb-1 block text-xs font-semibold text-neutral-700">
                  Precio unitario especial para este cliente ($):
                </label>
                <Input
                  type="number"
                  step="0.50"
                  placeholder="0.00"
                  value={specialPriceStr}
                  onChange={(e) => setSpecialPriceStr(e.target.value)}
                />
              </div>
            ) : (
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block text-xs font-semibold text-neutral-700">
                    Lleva (N piezas):
                  </label>
                  <Input
                    type="number"
                    min={2}
                    value={buyQty}
                    onChange={(e) => setBuyQty(parseInt(e.target.value) || 2)}
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-neutral-700">
                    Paga (M piezas):
                  </label>
                  <Input
                    type="number"
                    min={1}
                    value={payQty}
                    onChange={(e) => setPayQty(parseInt(e.target.value) || 1)}
                  />
                </div>
              </div>
            )}
          </div>
        )}

        {/* PASO 4: Vigencia y Confirmar */}
        {step === 4 && (
          <div className="space-y-3">
            <div>
              <label className="mb-1 block text-xs font-semibold text-neutral-700">
                Nombre público de la promoción:
              </label>
              <Input value={name} onChange={(e) => setName(e.target.value)} />
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-xs font-semibold text-neutral-700">
                  Fecha inicio (opcional):
                </label>
                <Input
                  type="date"
                  value={startDate}
                  onChange={(e) => setStartDate(e.target.value)}
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-semibold text-neutral-700">
                  Fecha fin (opcional):
                </label>
                <Input
                  type="date"
                  value={endDate}
                  onChange={(e) => setEndDate(e.target.value)}
                />
              </div>
            </div>

            <div className="rounded-xl border border-neutral-200 bg-neutral-50 p-3 text-xs space-y-1.5">
              <div className="font-semibold text-neutral-800">Resumen de la Promoción:</div>
              <div className="text-neutral-600">
                Tipo: <span className="font-medium text-neutral-900">{name}</span>
              </div>
              <div className="text-neutral-600">
                Productos alcanzados:{" "}
                <span className="font-medium text-neutral-900">
                  {selectedProductIds.length} producto(s)
                </span>
              </div>
              {promoType === "mayoreo" && (
                <div className="text-neutral-600">
                  Condición: Desde {minWholesalePieces} piezas a ${wholesalePriceStr} c/u
                </div>
              )}
              {promoType === "precio_cliente" && (
                <div className="text-neutral-600">
                  Cliente:{" "}
                  {customers.find((c) => c.id === selectedCustomerId)?.name ?? selectedCustomerId} · Precio: ${specialPriceStr}
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </Modal>
  );
}
