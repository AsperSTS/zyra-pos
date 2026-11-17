import { ArrowDownRight, ArrowUpRight, Minus } from "lucide-react";
import { cn } from "../ui";

/**
 * Cambio contra el periodo anterior: flecha, signo y porcentaje. El color acompaña a la
 * dirección, nunca la dice solo. Sin comparación posible se dice con palabras, sin inventar 0 %.
 */
export function Delta({ pct, against, className }: { pct: number | null; against: string; className?: string }) {
  if (pct === null) {
    return <span className={cn("text-[11px] text-muted", className)}>Sin comparación disponible</span>;
  }
  const rounded = Math.round(pct);
  const Icon = rounded > 0 ? ArrowUpRight : rounded < 0 ? ArrowDownRight : Minus;
  return (
    <span className={cn("inline-flex flex-wrap items-center gap-x-1 text-[11px] text-muted", className)}>
      <span className={cn("inline-flex items-center gap-0.5 font-semibold", rounded > 0 ? "text-lime" : rounded < 0 ? "text-danger" : "text-muted")}>
        <Icon size={13} strokeWidth={2.4} aria-hidden="true" />
        {rounded > 0 ? "+" : ""}
        {rounded}%
      </span>
      <span>contra {against}</span>
    </span>
  );
}
