import { useEffect, useState } from "react";
import { api } from "../../api";
import { money, qty } from "../../lib/format";
import type { Product } from "../../bindings";
import { Button, Modal, useToast } from "../../components/ui";

interface ConflictResolutionModalProps {
  open: boolean;
  onClose: () => void;
  barcode: string | null;
  onResolved: () => void;
}

export function ConflictResolutionModal({
  open,
  onClose,
  barcode,
  onResolved,
}: ConflictResolutionModalProps) {
  const notify = useToast();
  const [products, setProducts] = useState<Product[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [resolving, setResolving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open || !barcode) return;
    setSelectedId("");
    setError("");
    api.matchesByCode(barcode)
      .then((items) => {
        setProducts(items);
        if (items.length > 0 && items[0]) {
          setSelectedId(items[0].id);
        }
      })
      .catch((err) => setError(String(err)));
  }, [open, barcode]);

  if (!barcode) return null;

  const chosenProduct = products.find((p) => p.id === selectedId);

  const handleResolve = async () => {
    if (!selectedId) {
      setError("Seleccione el producto que conservará el código.");
      return;
    }
    setResolving(true);
    setError("");
    try {
      await api.resolveCodeConflict(barcode, selectedId);
      notify("Conflicto de código resuelto");
      onResolved();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setResolving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Resolver conflicto de código"
      subtitle={`Varios productos comparten el código: ${barcode}`}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={resolving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={handleResolve} disabled={resolving || !selectedId}>
            {resolving ? "Resolviendo…" : "Resolver conflicto"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        <p className="text-xs text-muted">
          Elija qué producto conservará este código de barras. Los demás productos usarán su código interno.
        </p>

        <div className="space-y-2">
          {products.map((product) => {
            const isSelected = product.id === selectedId;
            return (
              <button
                key={product.id}
                type="button"
                aria-pressed={isSelected}
                onClick={() => setSelectedId(product.id)}
                className={`w-full rounded-xl border p-3 text-left transition-colors ${
                  isSelected
                    ? "border-lime/50 bg-lime/10"
                    : "border-control-line bg-surface hover:border-line/80"
                }`}
              >
                <div className="flex items-start justify-between">
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-semibold">{product.name}</div>
                    <div className="mt-1 flex gap-2 text-xs text-muted">
                      <span>Código int: {product.internal_code || "—"}</span>
                      <span>Stock: {qty(product.stock_milli)}</span>
                    </div>
                  </div>
                  <div className="text-right text-sm font-bold tabular-nums">
                    {money(product.price_cents)}
                  </div>
                </div>
              </button>
            );
          })}
        </div>

        {chosenProduct && (
          <div className="rounded-xl border border-line bg-ink p-3 text-xs text-muted">
            <span className="font-semibold text-paper">{chosenProduct.name}</span> conservará el código{" "}
            <span className="font-mono text-lime">{barcode}</span>.
          </div>
        )}
      </div>
    </Modal>
  );
}
