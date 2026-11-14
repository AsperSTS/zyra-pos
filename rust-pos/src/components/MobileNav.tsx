import { useState } from "react";
import { Ellipsis, type LucideIcon } from "lucide-react";
import { cn } from "./ui";

export interface NavItem<T extends string> {
  id: T;
  label: string;
  short: string;
  icon: LucideIcon;
}

/** Cuántas pantallas caben en la barra del teléfono antes de pasar el resto a "Más". */
const DIRECT = 4;

/**
 * Barra inferior del teléfono. Con nueve pantallas los botones medían 40 px y los nombres se
 * encimaban: ahora van las cuatro de uso diario y "Más" abre el resto en una lista con
 * objetivos de 48 px (uso en exterior, AGENTS.md 9).
 */
export function MobileNav<T extends string>({
  items,
  primary,
  current,
  onSelect,
}: {
  items: NavItem<T>[];
  /** Pantallas que van directo en la barra, en orden; las que el rol no tenga se omiten. */
  primary: T[];
  current: T;
  onSelect: (id: T) => void;
}) {
  const [open, setOpen] = useState(false);
  const direct = primary
    .map((id) => items.find((item) => item.id === id))
    .filter((item): item is NavItem<T> => Boolean(item))
    .slice(0, DIRECT);
  const rest = items.filter((item) => !direct.includes(item));
  // Si sobra una sola, cabe en la barra y no hace falta "Más".
  const bar = rest.length === 1 ? [...direct, ...rest] : direct;
  const more = rest.length === 1 ? [] : rest;
  const inMore = more.some((item) => item.id === current);
  const tab = "flex min-h-14 flex-col items-center justify-center gap-1 text-[11px] font-semibold transition-colors";

  return (
    <nav aria-label="Pantallas" className="safe-bottom fixed inset-x-0 bottom-0 z-30 border-t border-line bg-surface md:hidden">
      {open && more.length > 0 && (
        <>
          <button type="button" aria-label="Cerrar menú" className="fixed inset-0 -z-10 bg-ink/60" onClick={() => setOpen(false)} />
          <div className="border-b border-line bg-surface p-2">
            {more.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
                aria-current={current === id ? "page" : undefined}
                onClick={() => {
                  setOpen(false);
                  onSelect(id);
                }}
                className={cn(
                  "flex min-h-12 w-full items-center gap-3 rounded-xl px-3 text-sm font-semibold",
                  current === id ? "bg-lime/10 text-lime" : "text-paper",
                )}
              >
                <Icon size={20} /> {label}
              </button>
            ))}
          </div>
        </>
      )}
      <div className="grid" style={{ gridTemplateColumns: `repeat(${bar.length + (more.length > 0 ? 1 : 0)}, minmax(0, 1fr))` }}>
        {bar.map(({ id, short, icon: Icon }) => (
          <button
            key={id}
            type="button"
            aria-current={current === id ? "page" : undefined}
            onClick={() => {
              setOpen(false);
              onSelect(id);
            }}
            className={cn(tab, current === id ? "text-lime" : "text-muted")}
          >
            <Icon size={22} />
            {short}
          </button>
        ))}
        {more.length > 0 && (
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen((value) => !value)}
            className={cn(tab, open || inMore ? "text-lime" : "text-muted")}
          >
            <Ellipsis size={22} />
            Más
          </button>
        )}
      </div>
    </nav>
  );
}
