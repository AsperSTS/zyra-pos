/**
 * Cumplimiento de la meta: barra con la marca de la meta. Si se pasó de la meta, la escala
 * crece para que la marca siga visible y el sobrante se vea.
 */
export function GoalBar({ actual, goal, format }: { actual: number; goal: number; format: (cents: number) => string }) {
  const reach = Math.max(actual, goal, 1);
  const filled = (actual / reach) * 100;
  const mark = (goal / reach) * 100;
  return (
    <div role="img" aria-label={`Vendido ${format(actual)} de una meta de ${format(goal)}`}>
      <div className="relative h-3 rounded-[4px] bg-viz-track">
        <span className={`absolute inset-y-0 left-0 rounded-[4px] ${actual >= goal ? "bg-viz-pos" : "bg-viz-neg"}`} style={{ width: `${filled}%`, minWidth: actual > 0 ? 2 : 0 }} />
        <span className="absolute -inset-y-1 w-0.5 bg-paper" style={{ left: `${mark}%` }} />
      </div>
      <div className="relative mt-2 h-4 text-xs text-muted" aria-hidden="true">
        <span className="absolute left-0">$0</span>
        <span className="absolute -translate-x-1/2 whitespace-nowrap" style={{ left: `${Math.min(Math.max(mark, 14), 86)}%` }}>
          meta
        </span>
      </div>
    </div>
  );
}
