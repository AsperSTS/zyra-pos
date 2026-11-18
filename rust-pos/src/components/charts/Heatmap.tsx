import { useState } from "react";
import { cn } from "../ui";

const DAYS = ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo"];
const SHORT = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];

type Slot = { day: number; hour: number; value: number };

const hourText = (hour: number) => `${String(hour).padStart(2, "0")}:00`;

/**
 * Mapa de calor de lunes a domingo por hora: cuanto más oscuro el cuadro, más se vendió.
 * Muestra solo las horas con ventas. Tocar o pasar el puntero sobre un cuadro dice su cifra;
 * debajo, las tres franjas más fuertes en texto (lo mismo sin depender del color).
 */
export function Heatmap({ heat, exact }: { heat: number[]; exact: (cents: number) => string }) {
  const [active, setActive] = useState<Slot | null>(null);
  const slots: Slot[] = heat.map((value, index) => ({ day: Math.floor(index / 24), hour: index % 24, value }));
  const used = slots.filter((s) => s.value > 0);
  if (used.length === 0) return <p className="py-8 text-center text-xs text-muted">Sin ventas en este periodo.</p>;

  const first = Math.min(...used.map((s) => s.hour));
  const last = Math.max(...used.map((s) => s.hour));
  const hours = Array.from({ length: last - first + 1 }, (_, i) => first + i);
  const max = Math.max(...used.map((s) => s.value));
  const strongest = [...used].sort((a, b) => b.value - a.value).slice(0, 3);
  // Escala por raíz: con una hora muy fuerte, las demás no quedan todas del mismo tono pálido.
  const shade = (value: number) => (value <= 0 ? 0 : 10 + 90 * Math.sqrt(value / max));
  const label = (s: Slot) => `${DAYS[s.day]} ${hourText(s.hour)} a ${hourText(s.hour + 1)}`;
  const summary = strongest.map((s) => `${label(s)}: ${exact(s.value)}`).join("; ");

  return (
    <figure aria-label={`Ventas por día y hora. Lo más fuerte: ${summary}`}>
      <div className="min-h-9 text-[13px]" aria-live="polite">
        {active ? (
          <>
            <span className="font-semibold tabular-nums">{exact(active.value)}</span>
            <span className="ml-2 text-muted">{label(active)}</span>
          </>
        ) : (
          <span className="text-muted">Seleccione un cuadro para ver su venta.</span>
        )}
      </div>
      <div className="flex gap-2" onPointerLeave={() => setActive(null)}>
        <div className="flex w-9 shrink-0 flex-col pt-10 text-xs text-muted" aria-hidden="true">
          {SHORT.map((d) => (
            <span key={d} className="flex h-6 items-center md:h-7">
              {d}
            </span>
          ))}
        </div>
        <div className="min-w-0 flex-1">
          {/* Qué son los números de arriba: horas del día, no días ni cantidades. */}
          <div className="h-5 text-center text-xs font-semibold text-paper" aria-hidden="true">
            Hora del día
          </div>
          <div className="flex h-5 text-xs text-muted" aria-hidden="true">
            {hours.map((h, i) => (
              <span key={h} className="min-w-0 flex-1 text-center">
                {i % (hours.length > 12 ? 3 : 2) === 0 ? h : ""}
              </span>
            ))}
          </div>
          {DAYS.map((day, d) => (
            <div key={day} className="flex" aria-hidden="true">
              {hours.map((h) => {
                const value = heat[d * 24 + h] ?? 0;
                const on = active?.day === d && active.hour === h;
                return (
                  <span
                    key={h}
                    onPointerEnter={() => setActive({ day: d, hour: h, value })}
                    onPointerDown={() => setActive({ day: d, hour: h, value })}
                    className={cn("m-px block h-[22px] min-w-0 flex-1 rounded-[3px] md:h-[26px]", on && "outline outline-2 outline-paper")}
                    style={{ backgroundColor: `color-mix(in srgb, var(--color-viz-brand) ${shade(value)}%, var(--color-card))` }}
                  />
                );
              })}
            </div>
          ))}
        </div>
      </div>
      <div className="mt-2 flex items-center justify-end gap-1.5 text-xs text-muted" aria-hidden="true">
        menos
        {[10, 32, 55, 78, 100].map((p) => (
          <span key={p} className="h-3 w-5 rounded-[3px]" style={{ backgroundColor: `color-mix(in srgb, var(--color-viz-brand) ${p}%, var(--color-card))` }} />
        ))}
        más
      </div>
      <ol className="mt-3 space-y-1 text-[13px]">
        {strongest.map((s, i) => (
          <li key={`${s.day}-${s.hour}`} className="flex justify-between gap-3">
            <span className="min-w-0 truncate">
              <span className="mr-2 text-muted">{i + 1}.</span>
              {label(s)}
            </span>
            <span className="shrink-0 font-semibold tabular-nums">{exact(s.value)}</span>
          </li>
        ))}
      </ol>
    </figure>
  );
}
