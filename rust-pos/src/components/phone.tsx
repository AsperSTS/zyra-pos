import type { ReactNode } from "react";
import { usePhone } from "../lib/usePhone";
import { Stat, cn } from "./ui";

export type StatItem = {
  label: string;
  value: ReactNode;
  hint?: string;
  tone?: "lime" | "danger" | "warn";
};

const toneText = { lime: "text-lime", danger: "text-danger", warn: "text-warn" } as const;

/**
 * Totales de una pantalla. En escritorio, tarjetas en rejilla (`className` da las columnas).
 * En teléfono, una sola franja que se desliza de lado: la lista es lo primero que se ve.
 */
export function StatRow({
  stats,
  className,
  phone: layout = "strip",
}: {
  stats: StatItem[];
  className?: string;
  /** `strip`: franja de una línea (los totales acompañan a una lista). `list`: renglones (los totales son el contenido). */
  phone?: "strip" | "list";
}) {
  const phone = usePhone();
  if (!phone) {
    return (
      <div className={cn("grid gap-2.5", className)}>
        {stats.map((s) => (
          <Stat key={s.label} {...s} />
        ))}
      </div>
    );
  }
  if (layout === "list") {
    return (
      <dl className="divide-y divide-line rounded-2xl border border-line bg-card">
        {stats.map((s) => (
          <div key={s.label} className="flex min-h-12 items-center justify-between gap-3 px-3.5 py-2">
            <dt className="min-w-0 text-[13px] text-muted">
              {s.label}
              {s.hint && <span className="block text-[11px]">{s.hint}</span>}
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
          <dt className="whitespace-nowrap text-[11px] text-muted">{s.label}</dt>
          <dd className={cn("whitespace-nowrap text-sm font-semibold tabular-nums", s.tone && toneText[s.tone])}>{s.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/**
 * Acción principal de la pantalla en teléfono: abajo a la derecha, al alcance del pulgar
 * derecho. En escritorio no se dibuja; ahí el botón va en el encabezado.
 */
export function PhoneAction({ onClick, icon, children }: { onClick: () => void; icon?: ReactNode; children: ReactNode }) {
  const phone = usePhone();
  if (!phone) return null;
  return (
    <button
      type="button"
      onClick={onClick}
      className="absolute bottom-4 right-4 z-20 inline-flex h-14 items-center gap-2 rounded-2xl bg-lime px-5 text-[15px] font-semibold text-ink shadow-lg shadow-black/25 active:scale-[0.98]"
    >
      {icon}
      {children}
    </button>
  );
}
