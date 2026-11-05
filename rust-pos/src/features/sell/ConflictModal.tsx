import { AlertTriangle } from "lucide-react";
import type { Product } from "../../bindings";
import { money, qty } from "../../lib/format";
import { Badge, Button, Card, Modal } from "../../components/ui";

export function ConflictModal({
  open,
  code,
  matches,
  onSelect,
  onClose,
}: {
  open: boolean;
  code: string;
  matches: Product[];
  onSelect: (product: Product) => void;
  onClose: () => void;
}) {
  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Código en conflicto"
      subtitle={`El código ${code} está asignado a ${matches.length} productos diferentes (R57).`}
    >
      <div className="space-y-3">
        <div className="flex items-center gap-2 rounded-xl border border-warn/30 bg-warn/10 p-3 text-xs text-warn">
          <AlertTriangle size={16} className="shrink-0" />
          <span>Seleccione el producto exacto que desea agregar a la venta:</span>
        </div>

        <div className="max-h-72 space-y-2 overflow-y-auto pr-1">
          {matches.map((product) => (
            <Card
              key={product.id}
              onClick={() => {
                onSelect(product);
                onClose();
              }}
              className="p-3 transition-colors hover:border-lime/60 cursor-pointer"
            >
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-sm font-semibold text-paper">
                      {product.name}
                    </span>
                    {product.internal_code && (
                      <Badge tone="muted">{product.internal_code}</Badge>
                    )}
                  </div>
                  <div className="mt-1 flex items-center gap-2 text-xs text-muted">
                    {product.category && <span>{product.category}</span>}
                    <span>·</span>
                    <span>Existencia: {qty(product.stock_milli)}</span>
                  </div>
                </div>
                <div className="text-right">
                  <div className="text-sm font-bold text-paper tabular-nums">
                    {money(product.price_cents)}
                  </div>
                </div>
              </div>
            </Card>
          ))}
        </div>

        <Button variant="secondary" onClick={onClose} className="w-full">
          Cancelar
        </Button>
      </div>
    </Modal>
  );
}
