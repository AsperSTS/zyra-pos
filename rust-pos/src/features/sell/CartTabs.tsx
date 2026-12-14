import { ShoppingCart } from "lucide-react";
import { money } from "../../lib/format";
import { usePhone } from "../../lib/usePhone";
import { cn } from "../../components/ui";

export interface CartSlotSummary {
  slot: number;
  itemCount: number;
  totalCents: number;
}

export function CartTabs({
  activeSlot,
  slots,
  onSelectSlot,
  compact = false,
}: {
  activeSlot: number;
  slots: CartSlotSummary[];
  onSelectSlot: (slot: number) => void;
  compact?: boolean;
}) {
  const phone = usePhone();
  const isCompact = compact || phone;

  return (
    <div
      className={cn(
        "no-scrollbar flex items-center gap-1.5 overflow-x-auto",
        isCompact ? "py-0.5" : "py-1",
      )}
    >
      {slots.map(({ slot, itemCount, totalCents }) => {
        const active = slot === activeSlot;
        return (
          <button
            key={slot}
            type="button"
            aria-pressed={active}
            onClick={() => onSelectSlot(slot)}
            className={cn(
              "flex shrink-0 items-center justify-center whitespace-nowrap rounded-xl border text-xs font-semibold transition-colors",
              isCompact ? "min-h-12 flex-1 gap-1.5 px-2.5" : "gap-2 px-3 py-1.5",
              active
                ? "border-lime/50 bg-lime/10 text-paper"
                : "border-control-line bg-surface text-muted hover:border-line hover:text-paper",
            )}
          >
            {!isCompact && (
              <span
                className={cn(
                  "hidden h-5 w-5 place-items-center rounded-md text-xs font-bold font-mono md:grid",
                  active ? "bg-lime text-ink" : "bg-surface text-muted",
                )}
              >
                F{slot}
              </span>
            )}
            <span>Carrito {slot}</span>
            {itemCount > 0 && (
              <span className="flex items-center gap-1 rounded-md bg-surface/80 px-1.5 py-0.5 text-xs tabular-nums font-mono">
                <ShoppingCart size={11} className={active ? "text-lime" : "text-muted"} />
                {isCompact ? itemCount : `${itemCount} · ${money(totalCents)}`}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
