import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Calendar, ChevronLeft, ChevronRight, X } from "lucide-react";
import { cn } from "./ui";

const MONTHS = [
  "Enero",
  "Febrero",
  "Marzo",
  "Abril",
  "Mayo",
  "Junio",
  "Julio",
  "Agosto",
  "Septiembre",
  "Octubre",
  "Noviembre",
  "Diciembre",
];

const WEEKDAYS = ["Lu", "Ma", "Mi", "Ju", "Vi", "Sá", "Do"];

export function parseIsoDate(iso: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) return null;
  const year = Number(m[1]);
  const month = Number(m[2]) - 1;
  const day = Number(m[3]);
  const d = new Date(year, month, day);
  return d.getFullYear() === year && d.getMonth() === month && d.getDate() === day ? d : null;
}

export function toIsoDate(year: number, month: number, day: number): string {
  const mm = String(month + 1).padStart(2, "0");
  const dd = String(day).padStart(2, "0");
  return `${year}-${mm}-${dd}`;
}

export function addDaysIso(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() + days);
  return toIsoDate(d.getFullYear(), d.getMonth(), d.getDate());
}

export function formatDisplayDate(iso: string): string {
  const d = parseIsoDate(iso);
  if (!d) return "";
  return d.toLocaleDateString("es-MX", { day: "2-digit", month: "short", year: "numeric" });
}

export function DatePicker({
  value,
  onChange,
  placeholder = "Sin fecha",
  "aria-label": ariaLabel,
}: {
  value: string;
  onChange: (iso: string) => void;
  placeholder?: string;
  "aria-label"?: string;
}) {
  const today = useMemo(() => new Date(), []);
  const selected = useMemo(() => parseIsoDate(value), [value]);
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const [viewYear, setViewYear] = useState(() => (selected ?? today).getFullYear());
  const [viewMonth, setViewMonth] = useState(() => (selected ?? today).getMonth());
  const rootRef = useRef<HTMLDivElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const open = pos !== null;

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (rootRef.current?.contains(target) || popoverRef.current?.contains(target)) return;
      setPos(null);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setPos(null);
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const toggle = () => {
    if (open) {
      setPos(null);
      return;
    }
    const base = selected ?? today;
    setViewYear(base.getFullYear());
    setViewMonth(base.getMonth());
    if (!rootRef.current) return;
    const rect = rootRef.current.getBoundingClientRect();
    const popWidth = 264;
    const popHeight = 296;
    const spaceBelow = window.innerHeight - rect.bottom;
    const top = spaceBelow >= popHeight + 8 ? rect.bottom + 6 : Math.max(8, rect.top - popHeight - 6);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - popWidth - 8));
    setPos({ top, left });
  };

  const prevMonth = () => {
    if (viewMonth === 0) {
      setViewMonth(11);
      setViewYear((y) => y - 1);
    } else {
      setViewMonth((m) => m - 1);
    }
  };

  const nextMonth = () => {
    if (viewMonth === 11) {
      setViewMonth(0);
      setViewYear((y) => y + 1);
    } else {
      setViewMonth((m) => m + 1);
    }
  };

  const days = useMemo(() => {
    const firstDay = new Date(viewYear, viewMonth, 1);
    const offset = (firstDay.getDay() + 6) % 7;
    const daysInMonth = new Date(viewYear, viewMonth + 1, 0).getDate();
    const cells: Array<{ day: number; iso: string } | null> = [];
    for (let i = 0; i < offset; i++) cells.push(null);
    for (let d = 1; d <= daysInMonth; d++) {
      cells.push({ day: d, iso: toIsoDate(viewYear, viewMonth, d) });
    }
    return cells;
  }, [viewYear, viewMonth]);

  const todayIso = toIsoDate(today.getFullYear(), today.getMonth(), today.getDate());

  return (
    <div ref={rootRef} className="relative">
      <div className="flex items-center">
        <button
          type="button"
          aria-label={ariaLabel}
          aria-expanded={open}
          onClick={toggle}
          className={cn(
            "flex h-11 w-full items-center gap-2.5 rounded-xl border bg-surface px-3.5 text-left text-sm transition-colors",
            open ? "border-lime/60" : "border-control-line hover:border-muted",
            value ? "pr-9 font-medium text-paper" : "text-muted",
          )}
        >
          <Calendar size={15} aria-hidden="true" className="shrink-0 text-muted" />
          <span className="truncate tabular-nums">
            {value ? formatDisplayDate(value) : placeholder}
          </span>
        </button>
        {value && (
          <button
            type="button"
            aria-label="Limpiar fecha"
            onClick={(e) => {
              e.stopPropagation();
              onChange("");
            }}
            className="absolute right-2 grid h-7 w-7 place-items-center rounded-md text-muted hover:bg-ink hover:text-paper"
          >
            <X size={14} />
          </button>
        )}
      </div>

      {pos &&
        createPortal(
          <div
            ref={popoverRef}
            style={{ top: pos.top, left: pos.left }}
            className="animate-pop fixed z-[70] w-[264px] rounded-xl border border-line bg-surface p-3 shadow-xl"
          >
            <div className="mb-2.5 flex items-center justify-between">
              <button
                type="button"
                onClick={prevMonth}
                aria-label="Mes anterior"
                className="grid h-7 w-7 place-items-center rounded-lg text-muted hover:bg-ink hover:text-paper"
              >
                <ChevronLeft size={15} />
              </button>
              <span className="text-xs font-semibold text-paper">
                {MONTHS[viewMonth]} {viewYear}
              </span>
              <button
                type="button"
                onClick={nextMonth}
                aria-label="Mes siguiente"
                className="grid h-7 w-7 place-items-center rounded-lg text-muted hover:bg-ink hover:text-paper"
              >
                <ChevronRight size={15} />
              </button>
            </div>

            <div className="mb-1 grid grid-cols-7 text-center text-xs font-semibold text-muted">
              {WEEKDAYS.map((w) => (
                <span key={w} className="py-1">
                  {w}
                </span>
              ))}
            </div>

            <div className="grid grid-cols-7 gap-0.5 text-center">
              {days.map((cell, idx) => {
                if (!cell) return <span key={`empty-${idx}`} />;
                const isSelected = value === cell.iso;
                const isToday = todayIso === cell.iso;
                return (
                  <button
                    key={cell.iso}
                    type="button"
                    onClick={() => {
                      onChange(cell.iso);
                      setPos(null);
                    }}
                    className={cn(
                      "grid h-8 w-full place-items-center rounded-lg text-xs tabular-nums transition-colors",
                      isSelected
                        ? "bg-paper font-bold text-surface"
                        : isToday
                          ? "border border-lime/50 font-semibold text-lime hover:bg-ink"
                          : "text-paper hover:bg-ink",
                    )}
                  >
                    {cell.day}
                  </button>
                );
              })}
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
