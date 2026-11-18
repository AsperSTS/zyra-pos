import { cn } from "../ui";

export type WaterfallStep = {
  label: string;
  value: number;
  /**
   * `total` parte de cero; `down` resta de lo que va; `unknown` también resta, pero en gris:
   * es una parte sin medir, no una pérdida. `info` se muestra aparte y no resta.
   */
  kind: "total" | "down" | "unknown" | "info";
  /** Texto breve bajo el nombre. */
  note?: string;
};

/**
 * Cascada horizontal de la venta a lo que queda: cada renglón es una barra sobre la misma
 * escala. Los totales salen de cero; lo que se resta cuelga de donde terminó el renglón
 * anterior. Lo que queda en negativo se dice con signo, no solo con color.
 */
export function Waterfall({ steps, format }: { steps: WaterfallStep[]; format: (cents: number) => string }) {
  let running = 0;
  const bars = steps.map((step) => {
    let start = 0;
    let end = step.value;
    const subtracts = step.kind === "down" || step.kind === "unknown";
    if (subtracts) {
      end = running;
      start = running - step.value;
    }
    if (step.kind !== "info") running = subtracts ? start : step.value;
    return { step, subtracts, start: Math.min(start, end), end: Math.max(start, end) };
  });
  const scale = Math.max(1, ...bars.map((b) => b.end));
  return (
    <ol className="space-y-3">
      {bars.map(({ step, subtracts, start, end }, index) => {
        const negative = step.value < 0;
        // La venta en gris oscuro (magnitud); restar costo o gastos es normal: gris. Lo que queda,
        // en verde si es ganancia y en rojo si es pérdida.
        const tone =
          step.kind === "down"
            ? "bg-muted/45"
            : step.kind === "unknown"
              ? "bg-muted/20 outline outline-1 -outline-offset-1 outline-dashed outline-muted/50"
              : step.kind === "info"
                ? "bg-viz-main-soft"
                : negative
                  ? "bg-viz-neg"
                  : index === 0
                    ? "bg-viz-main"
                    : "bg-viz-pos";
        return (
          <li key={step.label} className="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 md:grid-cols-[11rem_1fr_auto] md:items-center">
            <div className="min-w-0">
              <div className="text-[13px]">{step.label}</div>
              {step.note && <div className="text-xs text-muted">{step.note}</div>}
            </div>
            <div className="relative order-last col-span-2 h-3 rounded-r-[4px] bg-viz-track/60 md:order-none md:col-span-1" aria-hidden="true">
              {step.value !== 0 && (
                <span
                  className={cn("absolute inset-y-0 min-w-[2px] rounded-[3px]", tone)}
                  style={{ left: `${(Math.max(0, start) / scale) * 100}%`, width: `${((Math.max(0, end) - Math.max(0, start)) / scale) * 100}%` }}
                />
              )}
            </div>
            <div className="text-right text-[13px] font-semibold tabular-nums md:w-28">
              {subtracts && step.value > 0 ? "−" : ""}
              {format(Math.abs(step.value))}
              {negative && step.kind === "total" ? " (pérdida)" : ""}
            </div>
          </li>
        );
      })}
    </ol>
  );
}
