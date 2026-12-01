import type { LucideIcon } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { cn } from "./ui";

/**
 * Encabezado único de las pantallas: título, una línea que dice para qué sirve (solo en
 * escritorio), acciones a la derecha y, debajo, lo que la pantalla necesite (totales, filtros).
 * En el teléfono la acción principal va abajo a la derecha, no aquí (DESIGN.md, «Teléfono»).
 */
export function ScreenHeader({
  title,
  subtitle,
  actions,
  children,
}: {
  title: string;
  subtitle?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <header className="border-b border-line px-4 pb-3 pt-3 md:px-6 md:pb-4 md:pt-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-lg font-semibold tracking-tight">{title}</h1>
          {subtitle && <p className="hidden items-center gap-1.5 text-xs text-muted md:flex">{subtitle}</p>}
        </div>
        {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
      </div>
      {children}
    </header>
  );
}

export type ChipItem<T extends string> = { id: T; label: string; icon?: LucideIcon };

/**
 * Filtros o secciones de una pantalla como fichas. Activa = píldora negra con texto claro
 * (marca); las demás, solo texto. `tabs` las anuncia como pestañas; si no, como
 * botones de filtro. El borde derecho se desvanece para avisar que la tira se desplaza.
 */
export function FilterChips<T extends string>({
  items,
  value,
  onChange,
  label,
  tabs = false,
  className,
}: {
  items: ChipItem<T>[];
  value: T;
  onChange: (id: T) => void;
  label: string;
  tabs?: boolean;
  className?: string;
}) {
  // El borde se desvanece solo si la tira se desborda y aún queda por ver a la derecha.
  const strip = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState(false);
  useEffect(() => {
    const box = strip.current;
    if (!box) return;
    const measure = () => setMore(box.scrollWidth > box.clientWidth + 1 && box.scrollLeft + box.clientWidth < box.scrollWidth - 2);
    measure();
    box.addEventListener("scroll", measure, { passive: true });
    const watch = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    watch?.observe(box);
    return () => {
      box.removeEventListener("scroll", measure);
      watch?.disconnect();
    };
  }, [items.length]);
  return (
    <div
      ref={strip}
      role={tabs ? "tablist" : "group"}
      aria-label={label}
      className={cn("no-scrollbar -mx-1 flex gap-1.5 overflow-x-auto px-1 py-0.5", more && "fade-edge-x", className)}
    >
      {items.map(({ id, label: text, icon: Icon }) => {
        const active = id === value;
        return (
          <button
            key={id}
            type="button"
            role={tabs ? "tab" : undefined}
            aria-selected={tabs ? active : undefined}
            aria-pressed={tabs ? undefined : active}
            onClick={() => onChange(id)}
            className={cn(
              "inline-flex min-h-9 shrink-0 items-center gap-1.5 rounded-full border px-3.5 text-[13px] font-semibold transition-colors",
              active
                ? "border-paper bg-paper text-ink"
                : "border-control-line bg-surface text-muted hover:border-muted/60 hover:text-paper",
            )}
          >
            {Icon && <Icon size={14} aria-hidden="true" />}
            {/* La primera letra en mayúscula solo funciona en un bloque, no en el botón flex. */}
            <span className="inline-block first-letter:uppercase">{text}</span>
          </button>
        );
      })}
    </div>
  );
}
