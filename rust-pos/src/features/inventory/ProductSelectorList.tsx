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
    <div className="space-y-2">
      <div className="flex items-center gap-2">
        <div className="relative flex-1">
          <Search size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
          <Input
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder="Buscar producto por nombre o código…"
            data-enter="none"
            className="h-9 pl-8 text-xs"
          />
        </div>
        <Button size="sm" variant="ghost" onClick={onSelectAll}>
          Marcar todos
        </Button>
        <Button size="sm" variant="ghost" onClick={onClear} disabled={selectedIds.size === 0}>
          Limpiar
        </Button>
      </div>

      <div className="max-h-52 overflow-y-auto divide-y divide-line rounded-xl border border-control-line bg-surface">
        {products.length === 0 ? (
          <div className="p-4">
            <Empty title="Sin coincidencias" hint="Pruebe con otro término de búsqueda." />
          </div>
        ) : (
          products.map((p) => {
            const isSelected = p.id ? selectedIds.has(p.id) : false;
            return (
              <button
                key={p.id}
                type="button"
                role="checkbox"
                aria-checked={isSelected}
                onClick={() => p.id && onToggleProduct(p.id)}
                className={`flex w-full items-center justify-between gap-3 px-3 py-2.5 text-left text-xs transition-colors ${
                  isSelected ? "bg-lime/5 text-paper" : "text-paper hover:bg-ink/40"
                }`}
              >
                <div className="flex min-w-0 items-center gap-2.5">
                  <span
                    className={`grid h-4 w-4 shrink-0 place-items-center rounded border transition-colors ${
                      isSelected ? "border-lime bg-lime text-ink" : "border-control-line bg-surface"
                    }`}
                  >
                    {isSelected && <Check size={11} strokeWidth={3} />}
                  </span>
                  <span className="truncate font-medium text-paper">{p.name}</span>
                  <span className="shrink-0 font-mono text-xs text-muted">
                    {p.barcode || "sin código"}
                  </span>
                </div>
                <span className="shrink-0 font-semibold tabular-nums text-paper">
                  {money(p.price_cents)}
                </span>
              </button>
            );
          })
        )}
      </div>
    </div>
  );
}
