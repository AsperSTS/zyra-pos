import { ArrowDownUp, Pencil } from "lucide-react";
import type { Product } from "../../bindings";
import { money, qty } from "../../lib/format";
import { Button, Modal, cn } from "../../components/ui";

/**
 * Producto en teléfono: dos renglones y toda la fila se toca. Las acciones van en una hoja
 * inferior con su nombre, no en íconos pequeños a la orilla (DESIGN.md, «Teléfono»).
 */
export function ProductRowPhone({ product, onOpen }: { product: Product; onOpen: (product: Product) => void }) {
  const oversold = product.stock_milli < 0;
  const low = !oversold && product.stock_milli < product.stock_min_milli;
  const state = oversold ? "Sobregiro · " : low ? "Bajo mínimo · " : "";
  return (
    <button
      type="button"
      onClick={() => onOpen(product)}
      className="block w-full rounded-2xl border border-line bg-card px-3.5 py-2.5 text-left active:bg-surface"
    >
      <span className="flex items-baseline justify-between gap-3">
        <span className="min-w-0 truncate text-[15px] font-semibold">{product.name}</span>
        <span className="shrink-0 text-[15px] font-semibold tabular-nums">{money(product.price_cents)}</span>
      </span>
      <span className="mt-0.5 flex items-baseline justify-between gap-3 text-[13px] text-muted">
        <span className="min-w-0 truncate">
          {product.barcode || product.internal_code || "sin código"}
          {!product.active && " · Inactivo"}
        </span>
        <span className={cn("shrink-0 font-semibold tabular-nums", oversold ? "text-danger" : low && "text-warn")}>
          {state}
          {qty(product.stock_milli)} {product.unit}
        </span>
      </span>
    </button>
  );
}

/** Hoja inferior con las acciones de un producto. La más frecuente queda abajo, junto al pulgar. */
export function ProductActionsSheet({
  product,
  onClose,
  onStock,
  onEdit,
}: {
  product: Product | null;
  onClose: () => void;
  onStock: (product: Product) => void;
  onEdit: (product: Product) => void;
}) {
  if (!product) return null;
  const pick = (action: (product: Product) => void) => () => {
    onClose();
    action(product);
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={product.name}
      subtitle={`${money(product.price_cents)} · ${qty(product.stock_milli)} ${product.unit} en existencia`}
      footer={
        <div className="grid gap-2">
          <Button variant="secondary" className="h-12" onClick={pick(onEdit)}>
            <Pencil size={18} /> Editar producto
          </Button>
          <Button className="h-12" onClick={pick(onStock)}>
            <ArrowDownUp size={18} /> Entrada de stock
          </Button>
        </div>
      }
    >
      <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-[13px]">
        <dt className="text-muted">Código</dt>
        <dd className="text-right font-mono">{product.barcode || "sin código"}</dd>
        {product.category && (
          <>
            <dt className="text-muted">Categoría</dt>
            <dd className="text-right">{product.category}</dd>
          </>
        )}
        <dt className="text-muted">Mínimo</dt>
        <dd className="text-right tabular-nums">{qty(product.stock_min_milli)}</dd>
        {product.cost_cents != null && (
          <>
            <dt className="text-muted">Costo</dt>
            <dd className="text-right tabular-nums">{money(product.cost_cents)}</dd>
          </>
        )}
      </dl>
    </Modal>
  );
}
