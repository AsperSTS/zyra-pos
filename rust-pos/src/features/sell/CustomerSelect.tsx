import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, Search, User } from "lucide-react";
import type { Customer } from "../../bindings";
import { money } from "../../lib/format";
import { cn } from "../../components/ui";

interface CustomerOption {
  id: string;
  name: string;
  balanceCents: number;
}

export function CustomerSelect({
  customers,
  value,
  onChange,
  phone = false,
}: {
  customers: Customer[];
  value: string | null;
  onChange: (customerId: string | null) => void;
  phone?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const [highlight, setHighlight] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const listboxId = useId();

  const selectedCustomer = useMemo(
    () => (value ? customers.find((c) => c.id === value) ?? null : null),
    [customers, value],
  );

  const options = useMemo<CustomerOption[]>(() => {
    const q = filter.trim().toLowerCase();
    const base: CustomerOption[] = [{ id: "", name: "Público general", balanceCents: 0 }];
    const filtered = customers
      .filter((c) => !q || c.name.toLowerCase().includes(q))
      .map((c) => ({ id: c.id, name: c.name, balanceCents: c.balance_cents }));
    return q ? filtered : [...base, ...filtered];
  }, [customers, filter]);

  const showSearch = customers.length > 6;

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
        triggerRef.current?.focus();
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    if (showSearch) searchRef.current?.focus();
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, showSearch]);

  const selectOption = (id: string) => {
    onChange(id || null);
    setOpen(false);
    setFilter("");
    triggerRef.current?.focus();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        setHighlight(0);
        setOpen(true);
      }
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setHighlight((i) => Math.min(options.length - 1, i + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setHighlight((i) => Math.max(0, i - 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const target = options[highlight];
      if (target) selectOption(target.id);
    }
  };

  return (
    <div ref={rootRef} className="relative" onKeyDown={handleKeyDown}>
      <button
        ref={triggerRef}
        type="button"
        role="combobox"
        aria-label="Cliente de la venta"
        aria-expanded={open}
        aria-controls={listboxId}
        aria-haspopup="listbox"
        onClick={() => {
          setOpen((prev) => {
            if (!prev) {
              setFilter("");
              const idx = Math.max(0, options.findIndex((o) => o.id === (value ?? "")));
              setHighlight(idx);
            }
            return !prev;
          });
        }}
        className={cn(
          "flex w-full items-center justify-between gap-2.5 rounded-xl border bg-surface px-3.5 text-left text-paper transition-colors",
          open ? "border-lime/60" : "border-control-line hover:border-muted/60",
          phone ? "h-12 text-base" : "h-11 text-sm",
        )}
      >
        <span className="flex min-w-0 items-center gap-2.5">
          <User size={15} aria-hidden="true" className="shrink-0 text-muted" />
          <span className="truncate font-medium">
            {selectedCustomer ? selectedCustomer.name : "Público general"}
          </span>
        </span>
        <ChevronDown
          size={15}
          aria-hidden="true"
          className={cn(
            "shrink-0 text-muted transition-transform duration-150",
            open && "rotate-180 text-paper",
          )}
        />
      </button>

      {open && (
        <div
          id={listboxId}
          role="listbox"
          aria-label="Lista de clientes"
          className={cn(
            "animate-pop absolute inset-x-0 z-30 rounded-xl border border-line bg-surface p-1.5 shadow-lg",
            phone ? "bottom-full mb-1.5" : "top-full mt-1.5",
          )}
        >
          {showSearch && (
            <div className="relative mb-1.5">
              <Search
                size={14}
                aria-hidden="true"
                className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted"
              />
              <input
                ref={searchRef}
                type="text"
                value={filter}
                onChange={(e) => {
                  setFilter(e.target.value);
                  setHighlight(0);
                }}
                placeholder="Buscar cliente…"
                aria-label="Filtrar clientes"
                data-enter="none"
                className="h-9 w-full rounded-lg border border-line bg-ink/40 pl-8 pr-3 text-xs text-paper outline-none placeholder:text-muted focus:border-lime/60"
              />
            </div>
          )}

          <div className="max-h-56 space-y-0.5 overflow-y-auto">
            {options.length === 0 ? (
              <div className="px-3 py-2.5 text-center text-xs text-muted">
                Sin coincidencias
              </div>
            ) : (
              options.map((opt, idx) => {
                const isSelected = (value ?? "") === opt.id;
                const isHighlighted = idx === highlight;
                return (
                  <button
                    key={opt.id || "__general__"}
                    type="button"
                    role="option"
                    aria-selected={isSelected}
                    onPointerEnter={() => setHighlight(idx)}
                    onClick={() => selectOption(opt.id)}
                    className={cn(
                      "flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors",
                      isSelected
                        ? "bg-ink font-semibold text-paper"
                        : isHighlighted
                          ? "bg-ink/60 text-paper"
                          : "text-paper hover:bg-ink/60",
                    )}
                  >
                    <span className="min-w-0 truncate">{opt.name}</span>
                    <span className="flex shrink-0 items-center gap-2">
                      {opt.balanceCents > 0 && (
                        <span className="text-xs font-medium tabular-nums text-warn">
                          {money(opt.balanceCents)}
                        </span>
                      )}
                      {isSelected && (
                        <Check size={15} aria-hidden="true" className="text-lime" />
                      )}
                    </span>
                  </button>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
}
