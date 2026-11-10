import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { api } from "../../api";
import type { Customer, Product } from "../../bindings";
import { Button, Field, Input, Modal, Select, useToast } from "../../components/ui";
import { money, parseMoney, parseQty, qty } from "../../lib/format";

type OrderKind = "layaway" | "special_order";

type DraftItem = {
  productId?: string;
  name: string;
  qtyMilli: number;
  unitPriceCents: number;
};

export function NewOrderModal({
  open,
  onClose,
  products,
  customers,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  products: Product[];
  customers: Customer[];
  onCreated: () => void;
}) {
  const toast = useToast();
  const [kind, setKind] = useState<OrderKind>("layaway");
  const [customerId, setCustomerId] = useState("");
  const [items, setItems] = useState<DraftItem[]>([]);
  const [depositText, setDepositText] = useState("");
  const [depositMethod, setDepositMethod] = useState("efectivo");
  const [dueDateStr, setDueDateStr] = useState("");
  const [note, setNote] = useState("");
  const [loading, setLoading] = useState(false);

  // Formulario de artículo a agregar
  const [selectedProductId, setSelectedProductId] = useState("");
  const [customName, setCustomName] = useState("");
  const [customQtyText, setCustomQtyText] = useState("1");
  const [customPriceText, setCustomPriceText] = useState("");

  const selectedProduct = products.find((p) => p.id === selectedProductId);

  const totalCents = items.reduce(
    (sum, i) => sum + Math.round((i.unitPriceCents * i.qtyMilli) / 1000),
    0
  );
  const depositCents = parseMoney(depositText);
  const balanceCents = Math.max(0, totalCents - depositCents);

  const handleAddItem = () => {
    if (kind === "layaway") {
      if (!selectedProduct) {
        toast("Seleccione un producto del catálogo", "error");
        return;
      }
      const qMilli = parseQty(customQtyText);
      if (qMilli <= 0) {
        toast("Indique una cantidad válida", "error");
        return;
      }
      const available = selectedProduct.available_milli ?? selectedProduct.stock_milli;
      if (qMilli > available) {
        toast(`Solo hay ${qty(available)} disponibles para apartar`, "error");
        return;
      }
      setItems((prev) => [
        ...prev,
        {
          productId: selectedProduct.id,
          name: selectedProduct.name,
          qtyMilli: qMilli,
          unitPriceCents: selectedProduct.price_cents,
        },
      ]);
      setSelectedProductId("");
      setCustomQtyText("1");
    } else {
      if (!customName.trim()) {
        toast("Escriba la descripción del artículo a encargar", "error");
        return;
      }
      const qMilli = parseQty(customQtyText);
      const price = parseMoney(customPriceText);
      if (qMilli <= 0 || price <= 0) {
        toast("Cantidad y precio deben ser mayores a cero", "error");
        return;
      }
      setItems((prev) => [
        ...prev,
        {
          name: customName.trim(),
          qtyMilli: qMilli,
          unitPriceCents: price,
        },
      ]);
      setCustomName("");
      setCustomQtyText("1");
      setCustomPriceText("");
    }
  };

  const handleRemoveItem = (index: number) => {
    setItems((prev) => prev.filter((_, i) => i !== index));
  };

  const handleSubmit = async () => {
    if (!customerId) {
      toast("Seleccione un cliente", "error");
      return;
    }
    if (items.length === 0) {
      toast("Agregue al menos un artículo al pedido", "error");
      return;
    }
    if (depositCents < 0 || depositCents > totalCents) {
      toast("El anticipo no puede ser negativo ni mayor al total", "error");
      return;
    }

    setLoading(true);
    try {
      const dueMs = dueDateStr ? new Date(`${dueDateStr}T23:59:59`).getTime() : null;
      await api.createOrder({
        kind,
        customerId,
        items: items.map((i) => ({
          productId: i.productId ?? null,
          name: i.name,
          qtyMilli: i.qtyMilli,
          unitPriceCents: i.unitPriceCents,
        })),
        depositCents,
        depositMethod: depositCents > 0 ? depositMethod : null,
        dueDate: dueMs,
        note: note.trim() || null,
      });
      toast("Pedido registrado correctamente", "success");
      onCreated();
      onClose();
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setLoading(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Nuevo Pedido o Apartado"
      subtitle="Aparta piezas de tienda o registra un encargo personalizado"
      wide
      footer={
        <div className="flex items-center justify-between gap-3">
          <div className="text-xs text-muted">
            Total: <span className="font-bold text-paper">{money(totalCents)}</span> · Saldo:{" "}
            <span className="font-bold text-lime">{money(balanceCents)}</span>
          </div>
          <div className="flex gap-2">
            <Button variant="ghost" onClick={onClose} disabled={loading}>
              Cancelar
            </Button>
            <Button onClick={() => void handleSubmit()} disabled={loading || items.length === 0}>
              {loading ? "Guardando…" : "Registrar Pedido"}
            </Button>
          </div>
        </div>
      }
    >
      <div className="flex flex-col gap-4">
        {/* Selector de Tipo */}
        <div className="grid grid-cols-2 gap-2 rounded-xl bg-card p-1.5 border border-line">
          <button
            type="button"
            onClick={() => {
              setKind("layaway");
              setItems([]);
            }}
            className={`rounded-lg py-2 text-xs font-semibold transition-colors ${
              kind === "layaway" ? "bg-lime text-ink" : "text-muted hover:text-paper"
            }`}
          >
            Apartado (Catálogo)
          </button>
          <button
            type="button"
            onClick={() => {
              setKind("special_order");
              setItems([]);
            }}
            className={`rounded-lg py-2 text-xs font-semibold transition-colors ${
              kind === "special_order" ? "bg-lime text-ink" : "text-muted hover:text-paper"
            }`}
          >
            Encargo Especial
          </button>
        </div>

        {/* Cliente */}
        <Field label="Cliente">
          <Select value={customerId} onChange={(e) => setCustomerId(e.target.value)}>
            <option value="">-- Seleccionar cliente --</option>
            {customers.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} {c.phone ? `(${c.phone})` : ""}
              </option>
            ))}
          </Select>
        </Field>

        {/* Agregar Artículos */}
        <div className="rounded-xl border border-line bg-card/50 p-3">
          <div className="text-xs font-semibold text-paper mb-2">
            {kind === "layaway" ? "Agregar producto a apartar" : "Agregar detalle del encargo"}
          </div>
          {kind === "layaway" ? (
            <div className="flex flex-wrap items-center gap-2">
              <div className="flex-1 min-w-[200px]">
                <Select
                  aria-label="Producto a apartar"
                  value={selectedProductId}
                  onChange={(e) => setSelectedProductId(e.target.value)}
                >
                  <option value="">-- Elegir producto --</option>
                  {products.map((p) => {
                    const disp = p.available_milli ?? p.stock_milli;
                    return (
                      <option key={p.id} value={p.id} disabled={disp <= 0}>
                        {p.name} — {money(p.price_cents)} (Disp: {qty(disp)})
                      </option>
                    );
                  })}
                </Select>
              </div>
              <div className="w-24">
                <Input
                  type="text"
                  aria-label="Cantidad a apartar"
                  placeholder="Cantidad"
                  value={customQtyText}
                  onChange={(e) => setCustomQtyText(e.target.value)}
                />
              </div>
              <Button size="sm" type="button" onClick={handleAddItem}>
                <Plus size={16} /> Agregar
              </Button>
            </div>
          ) : (
            <div className="flex flex-wrap items-center gap-2">
              <div className="flex-1 min-w-[180px]">
                <Input
                  aria-label="Descripción del artículo"
                  placeholder="Descripción del artículo..."
                  value={customName}
                  onChange={(e) => setCustomName(e.target.value)}
                />
              </div>
              <div className="w-20">
                <Input
                  aria-label="Cantidad del encargo"
                  placeholder="Cant."
                  value={customQtyText}
                  onChange={(e) => setCustomQtyText(e.target.value)}
                />
              </div>
              <div className="w-28">
                <Input
                  aria-label="Precio unitario del encargo ($)"
                  placeholder="Precio $"
                  value={customPriceText}
                  onChange={(e) => setCustomPriceText(e.target.value)}
                />
              </div>
              <Button size="sm" type="button" onClick={handleAddItem}>
                <Plus size={16} /> Agregar
              </Button>
            </div>
          )}
        </div>

        {/* Lista de Artículos */}
        {items.length > 0 && (
          <div className="rounded-xl border border-line overflow-hidden">
            <table className="w-full text-xs">
              <thead className="bg-card text-muted border-b border-line">
                <tr>
                  <th className="py-2 px-3 text-left">Artículo</th>
                  <th className="py-2 px-3 text-right">Cant.</th>
                  <th className="py-2 px-3 text-right">Precio</th>
                  <th className="py-2 px-3 text-right">Subtotal</th>
                  <th className="py-2 px-3 text-center">Quitar</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {items.map((item, idx) => {
                  const sub = Math.round((item.unitPriceCents * item.qtyMilli) / 1000);
                  return (
                    <tr key={idx}>
                      <td className="py-2 px-3 font-medium text-paper">{item.name}</td>
                      <td className="py-2 px-3 text-right text-muted">{qty(item.qtyMilli)}</td>
                      <td className="py-2 px-3 text-right text-muted">
                        {money(item.unitPriceCents)}
                      </td>
                      <td className="py-2 px-3 text-right font-semibold text-paper">
                        {money(sub)}
                      </td>
                      <td className="py-2 px-3 text-center">
                        <button
                          type="button"
                          onClick={() => handleRemoveItem(idx)}
                          aria-label={`Quitar ${item.name}`}
                          className="text-muted hover:text-danger"
                        >
                          <Trash2 size={14} />
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}

        {/* Anticipo y Fecha */}
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <div>
            <Field label="Anticipo inicial (opcional, $0 permitido)">
              <Input
                placeholder="$0.00"
                value={depositText}
                onChange={(e) => setDepositText(e.target.value)}
              />
            </Field>
            <div className="mt-2 flex gap-2">
              {depositCents > 0 && (
                <Select
                  aria-label="Forma de pago del anticipo"
                  value={depositMethod}
                  onChange={(e) => setDepositMethod(e.target.value)}
                  className="w-36 shrink-0"
                >
                  <option value="efectivo">Efectivo</option>
                  <option value="tarjeta">Tarjeta</option>
                  <option value="transferencia">Transferencia</option>
                </Select>
              )}
            </div>
          </div>
          <Field label="Fecha de entrega pactada">
            <Input
              type="date"
              value={dueDateStr}
              onChange={(e) => setDueDateStr(e.target.value)}
            />
          </Field>
        </div>

        {/* Notas */}
        <Field label="Notas / Instrucciones">
          <Input
            placeholder="Color, medidas, requerimientos especiales..."
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
        </Field>
      </div>
    </Modal>
  );
}
