import { Check, Search } from "lucide-react";
import type { Product } from "../../bindings";
import { money } from "../../lib/format";
import { Button, Empty, Input } from "../../components/ui";

interface ProductSelectorListProps {
  products: Product[];
  selectedIds: Set<string>;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  onToggleProduct: (id: string) => void;
  onSelectAll: () => void;
  onClear: () => void;
}

export function ProductSelectorList({
  products,
  selectedIds,
  searchQuery,
  onSearchChange,
  onToggleProduct,
  onSelectAll,
  onClear,
}: ProductSelectorListProps) {
  return (
    <div className="rounded-xl border border-line bg-ink/30 p-2.5 space-y-2">
      <div className="flex items-center gap-2">
        <div className="relative flex-1">
          <Search size={14} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted" />
          <Input
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder="Buscar producto por nombre o código…"
            data-enter="none"
            className="pl-8 text-xs h-8"
          />
        </div>
        <Button size="sm" variant="ghost" onClick={onSelectAll}>
          Marcar todos
        </Button>
        <Button size="sm" variant="ghost" onClick={onClear}>
          Limpiar
        </Button>
      </div>

      <div className="max-h-44 overflow-y-auto space-y-1 pr-1">
        {products.length === 0 ? (
          <Empty title="Sin coincidencias" hint="Pruebe con otro término de búsqueda." />
        ) : (
          products.map((p) => {
            const isSelected = p.id ? selectedIds.has(p.id) : false;
            return (
              <div
                key={p.id}
                onClick={() => p.id && onToggleProduct(p.id)}
                className={`flex items-center justify-between p-2 rounded-lg border cursor-pointer text-xs transition-colors ${
                  isSelected
                    ? "border-lime/40 bg-lime/5 text-paper"
                    : "border-control-line bg-surface hover:border-line-soft text-muted"
                }`}
              >
                <div className="flex items-center gap-2 min-w-0">
                  <div
                    className={`w-4 h-4 rounded grid place-items-center border ${
                      isSelected ? "border-lime bg-lime text-ink" : "border-line"
                    }`}
                  >
                    {isSelected && <Check size={12} strokeWidth={3} />}
                  </div>
                  <span className="font-medium truncate text-paper">{p.name}</span>
                  <span className="font-mono text-xs text-muted">
                    {p.barcode || "sin código"}
                  </span>
                </div>
                <span className="font-semibold tabular-nums text-paper">
                  {money(p.price_cents)}
                </span>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
