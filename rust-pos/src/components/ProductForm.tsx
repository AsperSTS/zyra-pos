import { useEffect, useState } from "react";
import { api } from "../api";
import { parseMoney, parseQty, qty } from "../lib/format";
import type { Product } from "../bindings";
import { Button, Field, Input, Modal, Select, useToast } from "./ui";

export function ProductForm({
  open,
  onClose,
  product,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  product?: Product | null;
  onSaved: () => void;
}) {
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
  const [barcodes, setBarcodes] = useState("");
  const [active, setActive] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setName(product?.name || "");
    setBarcode(product?.barcode || "");
    setInternalCode(product?.internal_code || "");
    setCategory(product?.category || "");
    setPrice(product ? (product.price_cents / 100).toFixed(2) : "");
    setCost(
      product?.cost_cents != null ? (product.cost_cents / 100).toFixed(2) : "",
    );
    setStockMin(((product?.stock_min_milli ?? 5000) / 1000).toString());
    setInitialStock("0");
    setUnit(product?.unit || "PIEZA");
    setBarcodes(
      (product?.barcodes || []).map((item) => item.barcode).join(", "),
    );
    setActive(product?.active ?? true);
    setError("");
  }, [open, product]);

  const save = async () => {
    if (!name.trim()) {
      setError("Escribe el nombre del producto.");
      return;
    }
    if (!price.trim() || parseMoney(price) <= 0) {
      setError("Escribe un precio mayor que cero.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.saveProduct({
        id: product?.id || null,
        barcode: barcode.trim() || null,
        internalCode: internalCode.trim() || null,
        name: name.trim(),
        category: category.trim(),
        priceCents: parseMoney(price),
        costCents: cost.trim() === "" ? null : parseMoney(cost),
        unit,
        stockMinMilli: parseQty(stockMin),
        active,
        barcodes: barcodes
          .split(",")
          .map((code) => code.trim())
          .filter(Boolean)
          .map((code) => ({ barcode: code, label: "alterno" })),
        initialStockMilli: product ? 0 : parseQty(initialStock),
      });
      notify(product ? "Producto actualizado" : "Producto creado");
      onSaved();
      onClose();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={product ? "Editar producto" : "Nuevo producto"}
      subtitle={
        product
          ? `Stock actual: ${qty(product.stock_milli)} unidades`
          : "El código interno se genera solo si lo dejas vacío"
      }
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={save} disabled={saving}>
            {saving ? "Guardando…" : product ? "Guardar" : "Crear producto"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Nombre">
          <Input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="SABRITAS ORIGINAL 45G"
            autoFocus
          />
        </Field>

        <div className="grid grid-cols-2 gap-3">
          <Field label="Código de barras">
            <Input
              value={barcode}
              onChange={(event) => setBarcode(event.target.value)}
              placeholder="7501234567890"
              inputMode="numeric"
            />
          </Field>
          <Field label="Código interno">
            <Input
              value={internalCode}
              onChange={(event) => setInternalCode(event.target.value)}
              placeholder="0001"
              inputMode="numeric"
            />
          </Field>
        </div>

        <Field label="Códigos alternos" hint="Separados por coma. El caso Hot Wheels.">
          <Input
            value={barcodes}
            onChange={(event) => setBarcodes(event.target.value)}
            placeholder="7501234500081, 7501234500082"
          />
        </Field>

        <div className="grid grid-cols-2 gap-3">
          <Field label="Categoría">
            <Input
              value={category}
              onChange={(event) => setCategory(event.target.value)}
              placeholder="Botanas"
            />
          </Field>
          <Field label="Unidad">
            <Select value={unit} onChange={(event) => setUnit(event.target.value)}>
              <option value="PIEZA">Pieza</option>
              <option value="GRANEL">Granel</option>
            </Select>
          </Field>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Field label="Precio de venta">
            <Input
              value={price}
              onChange={(event) => setPrice(event.target.value)}
              placeholder="18.00"
              inputMode="decimal"
            />
          </Field>
          <Field label="Costo" hint="Vacío = costo desconocido">
            <Input
              value={cost}
              onChange={(event) => setCost(event.target.value)}
              placeholder="13.00"
              inputMode="decimal"
            />
          </Field>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Field label="Stock mínimo">
            <Input
              value={stockMin}
              onChange={(event) => setStockMin(event.target.value)}
              inputMode="decimal"
            />
          </Field>
          {!product && (
            <Field label="Stock inicial">
              <Input
                value={initialStock}
                onChange={(event) => setInitialStock(event.target.value)}
                inputMode="decimal"
              />
            </Field>
          )}
        </div>

        <label className="flex items-center gap-2.5 rounded-xl border border-line bg-ink px-3 py-3">
          <input
            type="checkbox"
            checked={active}
            onChange={(event) => setActive(event.target.checked)}
            className="h-4 w-4 accent-[#c6f24e]"
          />
          <span className="text-sm">Producto activo (visible en la caja)</span>
        </label>

        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}
