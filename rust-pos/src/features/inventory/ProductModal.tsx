import { useEffect, useState } from "react";
import { Plus, X } from "lucide-react";
import { api } from "../../api";
import { money, parseMoney, parseQty, qty } from "../../lib/format";
import type { Product } from "../../bindings";
import { Button, Field, Input, Modal, Select, useToast } from "../../components/ui";

interface ProductModalProps {
  open: boolean;
  onClose: () => void;
  product?: Product | null;
  onSaved: () => void;
}

export function ProductModal({ open, onClose, product, onSaved }: ProductModalProps) {
  const notify = useToast();
  const [name, setName] = useState("");
  const [barcode, setBarcode] = useState("");
  const [internalCode, setInternalCode] = useState("");
  const [category, setCategory] = useState("");
  const [price, setPrice] = useState("");
  const [cost, setCost] = useState("");
  const [stockMin, setStockMin] = useState("5");
  const [initialStock, setInitialStock] = useState("0");
  const [unit, setUnit] = useState("PIEZA");
  const [altCodes, setAltCodes] = useState<string[]>([]);
  const [newAltCode, setNewAltCode] = useState("");
  const [active, setActive] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [confirmPriceChange, setConfirmPriceChange] = useState(false);

  useEffect(() => {
    if (!open) return;
    setName(product?.name || "");
    setBarcode(product?.barcode || "");
    setInternalCode(product?.internal_code || "");
    setCategory(product?.category || "");
    setPrice(product ? (product.price_cents / 100).toFixed(2) : "");
    setCost(product?.cost_cents != null ? (product.cost_cents / 100).toFixed(2) : "");
    setStockMin(((product?.stock_min_milli ?? 5000) / 1000).toString());
    setInitialStock("0");
    setUnit(product?.unit || "PIEZA");
    setAltCodes((product?.barcodes || []).map((b) => b.barcode));
    setNewAltCode("");
    setActive(product?.active ?? true);
    setError("");
    setConfirmPriceChange(false);
  }, [open, product]);

  const handleAssignEan13 = async () => {
    if (!product?.id) return;
    try {
      const code = await api.assignInternalEan13(product.id);
      setBarcode(code);
      notify(`EAN-13 interno asignado: ${code}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const parsedPrice = parseMoney(price);
  const priceChanged = product && parsedPrice !== product.price_cents;

  const handleAddAltCode = () => {
    const trimmed = newAltCode.trim();
    if (!trimmed || altCodes.includes(trimmed) || trimmed === barcode.trim()) return;
    setAltCodes([...altCodes, trimmed]);
    setNewAltCode("");
  };

  const handleSave = async () => {
    if (!name.trim()) return setError("Escribe el nombre del producto.");
    if (!price.trim() || parsedPrice <= 0) return setError("Escribe un precio mayor que cero.");
    if (priceChanged && !confirmPriceChange) return setConfirmPriceChange(true);

    setSaving(true);
    setError("");
    try {
      await api.saveProduct({
        id: product?.id || null,
        barcode: barcode.trim() || null,
        internalCode: internalCode.trim() || null,
        name: name.trim(),
        category: category.trim(),
        priceCents: parsedPrice,
        costCents: cost.trim() === "" ? null : parseMoney(cost),
        unit,
        stockMinMilli: parseQty(stockMin),
        active,
        barcodes: altCodes.map((code) => ({ barcode: code, label: "alterno" })),
        initialStockMilli: product ? 0 : parseQty(initialStock),
      });
      notify(product ? "Producto actualizado" : "Producto creado");
      onSaved();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={confirmPriceChange ? "Confirmar cambio de precio" : product ? "Editar producto" : "Nuevo producto"}
      subtitle={confirmPriceChange ? product?.name : product ? `Stock: ${qty(product.stock_milli)} ${product.unit}` : "Código interno auto si está vacío"}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={confirmPriceChange ? () => setConfirmPriceChange(false) : onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={handleSave} disabled={saving}>
            {saving ? "Guardando…" : confirmPriceChange ? "Cambiar precio" : product ? "Guardar cambios" : "Crear producto"}
          </Button>
        </div>
      }
    >
      {confirmPriceChange && product ? (
        <div className="rounded-xl border border-line bg-ink p-4 text-center">
          <div className="text-xs uppercase tracking-wider text-muted">Precio antes → después</div>
          <div className="mt-2 text-2xl font-bold tabular-nums">
            <span className="text-muted line-through">{money(product.price_cents)}</span> → <span className="text-lime">{money(parsedPrice)}</span>
          </div>
          <p className="mt-2 text-xs text-muted">Esta acción modificará el precio de venta vigente para este producto.</p>
        </div>
      ) : (
        <div className="space-y-3">
          {error && <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">{error}</div>}
          <Field label="Nombre del producto">
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="Ej. SABRITAS 45G" autoFocus />
          </Field>
          <div className="grid grid-cols-2 gap-2">
            <div>
              <Field label="Código principal">
                <Input value={barcode} onChange={(e) => setBarcode(e.target.value)} placeholder="75010111..." />
              </Field>
              {product?.id && !barcode && (
                <button
                  type="button"
                  onClick={() => void handleAssignEan13()}
                  className="mt-1 text-[11px] text-lime hover:underline font-medium cursor-pointer"
                >
                  Asignar EAN-13 interno
                </button>
              )}
            </div>
            <Field label="Código interno" hint="Auto si vacío">
              <Input value={internalCode} onChange={(e) => setInternalCode(e.target.value)} placeholder="00042" />
            </Field>
          </div>
          <div className="rounded-xl border border-line bg-ink/50 p-2.5">
            <div className="text-xs font-semibold text-muted">Códigos de barra alternos (R57)</div>
            <div className="mt-1.5 flex gap-1.5">
              <Input value={newAltCode} onChange={(e) => setNewAltCode(e.target.value)} placeholder="Código alterno" onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), handleAddAltCode())} />
              <Button size="sm" variant="secondary" onClick={handleAddAltCode}><Plus size={14} /></Button>
            </div>
            {altCodes.length > 0 && (
              <div className="mt-2 flex flex-wrap gap-1.5">
                {altCodes.map((code, idx) => (
                  <span key={idx} className="inline-flex items-center gap-1 rounded-md border border-line bg-card px-2 py-0.5 text-xs font-mono">
                    {code}
                    <button type="button" onClick={() => setAltCodes(altCodes.filter((_, i) => i !== idx))} className="text-muted hover:text-danger"><X size={12} /></button>
                  </span>
                ))}
              </div>
            )}
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Field label="Categoría">
              <Input value={category} onChange={(e) => setCategory(e.target.value)} placeholder="Botanas" />
            </Field>
            <Field label="Unidad de medida (R58)">
              <Select value={unit} onChange={(e) => setUnit(e.target.value)}>
                <option value="PIEZA">Pieza (entera)</option>
                <option value="KG">Kilogramo (decimal)</option>
                <option value="LITRO">Litro (decimal)</option>
                <option value="METRO">Metro (decimal)</option>
              </Select>
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Field label="Precio de venta ($)">
              <Input value={price} onChange={(e) => setPrice(e.target.value)} inputMode="decimal" placeholder="15.00" />
            </Field>
            <Field label="Costo unitario ($)" hint="Opcional">
              <Input value={cost} onChange={(e) => setCost(e.target.value)} inputMode="decimal" placeholder="10.00" />
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Field label="Stock mínimo">
              <Input value={stockMin} onChange={(e) => setStockMin(e.target.value)} inputMode="decimal" placeholder="5" />
            </Field>
            {!product && (
              <Field label="Stock inicial">
                <Input value={initialStock} onChange={(e) => setInitialStock(e.target.value)} inputMode="decimal" placeholder="0" />
              </Field>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
