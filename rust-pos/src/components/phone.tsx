import { useEffect, useState, type ReactNode } from "react";
import { usePhone } from "../lib/usePhone";
import { Stat, cn } from "./ui";

export type StatItem = {
  label: string;
  value: ReactNode;
  hint?: string;
  tone?: "lime" | "danger" | "warn";
};

const toneText = { lime: "text-paper", danger: "text-danger", warn: "text-warn" } as const;

/**
 * Totales de una pantalla. En escritorio, tarjetas en rejilla (`className` da las columnas).
 * En teléfono, una sola franja que se desliza de lado: la lista es lo primero que se ve.
 */
export function StatRow({
  stats,
  className,
  phone: layout = "strip",
  compact = false,
}: {
  stats: StatItem[];
  className?: string;
  /** `strip`: franja de una línea (los totales acompañan a una lista). `list`: renglones (los totales son el contenido). */
  phone?: "strip" | "list";
  /** También en escritorio, los totales van en una franja: la lista es lo que importa. */
  compact?: boolean;
}) {
  const phone = usePhone();
  if (!phone && !compact) {
    return (
      <div className={cn("grid gap-2.5", className)}>
        {stats.map((s) => (
          <Stat key={s.label} {...s} />
        ))}
      </div>
    );
  }
  if (layout === "list" && phone) {
    return (
      <dl className="divide-y divide-line rounded-2xl border border-line bg-card">
        {stats.map((s) => (
          <div key={s.label} className="flex min-h-12 items-center justify-between gap-3 px-3.5 py-2">
            <dt className="min-w-0 text-[13px] text-muted">
              {s.label}
              {s.hint && <span className="block text-xs">{s.hint}</span>}
            </dt>
            <dd className={cn("shrink-0 text-base font-semibold tabular-nums", s.tone && toneText[s.tone])}>{s.value}</dd>
          </div>
        ))}
      </dl>
    );
  }
  return (
    <dl className="no-scrollbar flex divide-x divide-line overflow-x-auto rounded-xl border border-line bg-card">
      {stats.map((s) => (
        <div key={s.label} className="min-w-fit flex-1 px-3 py-2">
          <dt className="whitespace-nowrap text-xs text-muted">{s.label}</dt>
          <dd className={cn("whitespace-nowrap text-sm font-semibold tabular-nums", s.tone && toneText[s.tone])}>{s.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/**
 * Acción principal de la pantalla en teléfono: abajo a la derecha, al alcance del pulgar
 * derecho. Al bajar por la lista se encoge a un círculo con el ícono para no tapar renglones;
 * al subir vuelve a mostrar su nombre. En escritorio no se dibuja: ahí el botón va en el encabezado.
 */
export function PhoneAction({ onClick, icon, children }: { onClick: () => void; icon?: ReactNode; children: string }) {
  const phone = usePhone();
  const [compact, setCompact] = useState(false);
  useEffect(() => {
    if (!phone) return;
    const last = new WeakMap<EventTarget, number>();
    // El desplazamiento no burbujea: se escucha en captura, en cualquier lista de la pantalla.
    const onScroll = (event: Event) => {
      const box = event.target;
      if (!(box instanceof HTMLElement)) return;
      const before = last.get(box) ?? 0;
      last.set(box, box.scrollTop);
      if (box.scrollTop <= 24) setCompact(false);
      else if (Math.abs(box.scrollTop - before) > 4) setCompact(box.scrollTop > before);
    };
    document.addEventListener("scroll", onScroll, true);
    return () => document.removeEventListener("scroll", onScroll, true);
  }, [phone]);
  if (!phone) return null;
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={children}
      className={cn(
        "absolute bottom-4 right-4 z-20 inline-flex h-14 items-center justify-center gap-2 rounded-2xl bg-lime text-[15px] font-semibold text-ink shadow-lg shadow-black/25 transition-[padding] duration-150 active:scale-[0.98]",
        compact ? "w-14 px-0" : "px-5",
      )}
    >
      {icon}
      {!compact && children}
    </button>
  );
}
