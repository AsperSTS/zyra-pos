import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ComponentPropsWithRef,
  type ReactNode,
  type SelectHTMLAttributes,
} from "react";
import { CheckCircle2, X, XCircle } from "lucide-react";

export function cn(...classes: (string | false | null | undefined)[]) {
  return classes.filter(Boolean).join(" ");
}

type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
type ButtonSize = "sm" | "md" | "lg";

const buttonVariants: Record<ButtonVariant, string> = {
  primary:
    "bg-lime text-ink hover:bg-lime-dim active:scale-[0.98]",
  secondary:
    "bg-surface text-paper border border-control-line hover:bg-line-soft active:scale-[0.98]",
  ghost: "text-muted hover:text-paper hover:bg-card active:scale-[0.98]",
  danger:
    "bg-danger/10 text-danger border border-danger/30 hover:bg-danger/20 active:scale-[0.98]",
};

const buttonSizes: Record<ButtonSize, string> = {
  sm: "h-9 px-3 text-[13px] rounded-lg gap-1.5",
  md: "h-11 px-4 text-sm rounded-xl gap-2",
  lg: "h-14 px-6 text-base rounded-2xl gap-2.5",
};

export function Button({
  variant = "primary",
  size = "md",
  className,
  children,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: ButtonSize;
}) {
  return (
    <button
      data-variant={variant}
      className={cn(
        "inline-flex items-center justify-center font-semibold transition-all duration-150 disabled:pointer-events-none disabled:opacity-40",
        buttonVariants[variant],
        buttonSizes[size],
        className,
      )}
      {...props}
    >
      {children}
    </button>
  );
}

export function Card({
  className,
  children,
  onClick,
  label,
}: {
  className?: string;
  children: ReactNode;
  onClick?: () => void;
  /** Nombre accesible: la tarjeta se anuncia como un grupo con ese nombre. */
  label?: string;
}) {
  return (
    <div
      role={label ? "group" : undefined}
      aria-label={label}
      onClick={onClick}
      className={cn(
        "rounded-2xl border border-line bg-card",
        onClick && "cursor-pointer transition-colors hover:border-lime/30",
        className,
      )}
    >
      {children}
    </div>
  );
}

/** Ventanas abiertas, de la más vieja a la más nueva. */
const openModals: symbol[] = [];

const FOCUSABLE = 'a[href], button:not(:disabled), input:not(:disabled):not([type="hidden"]), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** Tipos de campo en los que Enter confirma la ventana (no en casillas, botones ni archivos). */
const ENTER_SUBMITS = new Set(["text", "number", "tel", "email", "password", "date", "time", "url"]);

/**
 * Ventana modal accesible: `role="dialog"`, foco atrapado dentro, foco devuelto al cerrar,
 * Esc cierra solo la de arriba y Enter en un campo confirma con el botón principal del pie.
 * Un campo que usa Enter para otra cosa (buscadores) lleva `data-enter="none"`.
 */
export function Modal({
  open,
  onClose,
  title,
  subtitle,
  children,
  footer,
  wide = false,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  subtitle?: string;
  children: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
}) {
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const token = Symbol("modal");
    openModals.push(token);
    const onKey = (event: KeyboardEvent) => {
      // Con ventanas apiladas (ticket → devolución → PIN), Esc cierra solo la de arriba.
      if (event.key === "Escape" && openModals[openModals.length - 1] === token) onClose();
    };
    window.addEventListener("keydown", onKey);
    // El foco entra a la ventana y, al cerrarla, regresa a donde estaba.
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const box = dialog.current;
    if (box && !box.contains(document.activeElement)) {
      const first = box.querySelector<HTMLElement>("[data-modal-body]")?.querySelector<HTMLElement>(FOCUSABLE) ?? box;
      first.focus({ preventScroll: true });
    }
    return () => {
      window.removeEventListener("keydown", onKey);
      const index = openModals.indexOf(token);
      if (index >= 0) openModals.splice(index, 1);
      if (before?.isConnected) before.focus({ preventScroll: true });
    };
  }, [open, onClose]);

  if (!open) return null;

  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const box = dialog.current;
    if (!box || event.defaultPrevented) return;
    if (event.key === "Tab") {
      const items = [...box.querySelectorAll<HTMLElement>(FOCUSABLE)];
      const [first, last] = [items[0], items[items.length - 1]];
      if (!first || !last) return;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
      return;
    }
    const target = event.target;
    if (event.key !== "Enter" || event.nativeEvent.isComposing || !(target instanceof HTMLInputElement)) return;
    if (!ENTER_SUBMITS.has(target.type) || target.dataset.enter === "none") return;
    const actions = box.querySelectorAll<HTMLButtonElement>('[data-modal-footer] button[data-variant="primary"], [data-modal-footer] button[data-variant="danger"]');
    const main = actions[actions.length - 1];
    if (main && !main.disabled) {
      event.preventDefault();
      main.click();
    }
  };

  return (
    <div
      className="fixed inset-x-0 top-0 z-50 flex items-end justify-center bg-black/75 sm:items-center"
      style={{ height: "var(--app-height, 100dvh)" }}
    >
      <div className="absolute inset-0" onClick={onClose} />
      <div
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={onKeyDown}
        className={cn(
          "animate-slide-up relative flex max-h-[calc(var(--app-height,100dvh)*0.92)] w-full flex-col overflow-hidden rounded-t-3xl border border-line bg-surface shadow-2xl outline-none sm:rounded-3xl",
          wide ? "sm:max-w-3xl" : "sm:max-w-lg",
        )}
      >
        <div className="flex items-start justify-between gap-4 border-b border-line px-6 py-4">
          <div>
            <h2 id={titleId} className="text-base font-semibold tracking-tight">{title}</h2>
            {subtitle && (
              <p className="mt-0.5 text-xs text-muted tabular-nums">{subtitle}</p>
            )}
          </div>
          <button
            onClick={onClose}
            className="grid h-9 w-9 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-ink hover:text-paper"
            aria-label="Cerrar"
          >
            <X size={18} />
          </button>
        </div>
        <div data-modal-body className="flex-1 overflow-y-auto px-6 py-5">{children}</div>
        {footer && (
          <div
            data-modal-footer
            className="border-t border-line bg-surface px-6 pt-4 pb-[calc(1rem+env(safe-area-inset-bottom))]"
          >
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}

export function Field({
  label,
  hint,
  children,
  className,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <label className={cn("block", className)}>
      <span className="mb-1.5 block text-xs font-semibold uppercase tracking-wider text-muted">
        {label}
      </span>
      {children}
      {hint && <span className="mt-1 block text-xs text-muted">{hint}</span>}
    </label>
  );
}

export function Input({
  className,
  ...props
}: ComponentPropsWithRef<"input">) {
  return (
    <input
      className={cn(
        "h-11 w-full rounded-xl border border-control-line bg-surface px-3.5 text-sm text-paper outline-none transition-colors placeholder:text-muted focus:border-lime/60",
        className,
      )}
      {...props}
    />
  );
}

export function Select({
  className,
  children,
  ...props
}: SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select
      className={cn(
        "h-11 w-full appearance-none rounded-xl border border-control-line bg-surface px-3.5 text-sm text-paper outline-none transition-colors focus:border-lime/60",
        className,
      )}
      {...props}
    >
      {children}
    </select>
  );
}

type Tone = "lime" | "muted" | "danger" | "warn" | "info";

const badgeTones: Record<Tone, string> = {
  // `lime` es el estado bueno (abierta, lista, a favor): verde menta, como en la marca.
  lime: "bg-good-soft text-good border-transparent",
  muted: "bg-ink text-muted border-line",
  danger: "bg-danger/10 text-danger border-danger/20",
  warn: "bg-warn/10 text-warn border-warn/20",
  info: "bg-info/10 text-info border-info/20",
};

export function Badge({
  tone = "muted",
  children,
  className,
}: {
  tone?: Tone;
  children: ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs font-semibold uppercase tracking-wide",
        badgeTones[tone],
        className,
      )}
    >
      {children}
    </span>
  );
}

export function Stat({
  label,
  value,
  hint,
  tone,
}: {
  label: string;
  value: ReactNode;
  hint?: string;
  tone?: "lime" | "danger" | "warn";
}) {
  return (
    <div className="rounded-2xl border border-line bg-card px-4 py-3.5">
      <div className="text-[13px] text-muted">
        {label}
      </div>
      <div
        className={cn(
          "mt-1 text-xl font-semibold tracking-tight tabular-nums",
          tone === "lime" && "text-paper",
          tone === "danger" && "text-danger",
          tone === "warn" && "text-warn",
        )}
      >
        {value}
      </div>
      {hint && <div className="mt-0.5 text-xs text-muted">{hint}</div>}
    </div>
  );
}

export function Empty({
  icon,
  title,
  hint,
  action,
}: {
  icon?: ReactNode;
  title: string;
  hint?: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-14 text-center">
      {icon && (
        <div className="mb-3 grid h-12 w-12 place-items-center rounded-2xl border border-line bg-card text-muted">
          {icon}
        </div>
      )}
      <div className="text-sm font-semibold">{title}</div>
      {hint && <div className="mt-1 max-w-xs text-xs text-muted">{hint}</div>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function Spinner({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "inline-block h-4 w-4 animate-spin rounded-full border-2 border-current border-t-transparent",
        className,
      )}
    />
  );
}

export function LoadingScreen() {
  return (
    <div role="status" aria-live="polite" className="grid h-full place-items-center bg-ink text-paper">
      <div className="flex flex-col items-center gap-3">
        <span className="inline-block h-8 w-8 animate-spin rounded-full border-[3px] border-line border-t-lime" />
        <span className="text-sm text-muted">Cargando</span>
      </div>
    </div>
  );
}

type ToastKind = "success" | "error" | "info";
type ToastItem = { id: number; kind: ToastKind; text: string };

const ToastContext = createContext<(text: string, kind?: ToastKind) => void>(
  () => {},
);

export function useToast() {
  return useContext(ToastContext);
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);

  const notify = useCallback((text: string, kind: ToastKind = "success") => {
    const id = Date.now() + Math.random();
    setItems((current) => [...current, { id, kind, text }]);
    window.setTimeout(() => {
      setItems((current) => current.filter((item) => item.id !== id));
    }, 3600);
  }, []);

  const value = useMemo(() => notify, [notify]);

  return (
    <ToastContext.Provider value={value}>
      {children}
      {/* Móvil: arriba al centro para no tapar navegación ni cobro; escritorio: abajo a la izquierda junto a la barra lateral. */}
      <div aria-live="polite" className="pointer-events-none fixed left-1/2 top-[calc(env(safe-area-inset-top)+3rem)] z-[60] flex w-[min(92vw,420px)] -translate-x-1/2 flex-col gap-2 md:bottom-6 md:left-[15rem] md:top-auto md:translate-x-0 md:flex-col-reverse">
        {items.map((item) => (
          <div
            key={item.id}
            className={cn(
              "animate-pop pointer-events-auto flex items-start gap-2.5 rounded-xl border px-3.5 py-3 text-sm shadow-xl",
              item.kind === "success" &&
                "border-lime/25 bg-surface text-paper",
              item.kind === "error" &&
                "border-danger/30 bg-surface text-paper",
              item.kind === "info" &&
                "border-info/25 bg-surface text-paper",
            )}
          >
            {item.kind === "success" ? (
              <CheckCircle2 size={17} className="mt-0.5 shrink-0 text-good" />
            ) : item.kind === "error" ? (
              <XCircle size={17} className="mt-0.5 shrink-0 text-danger" />
            ) : (
              <CheckCircle2 size={17} className="mt-0.5 shrink-0 text-info" />
            )}
            <span className="leading-snug">{item.text}</span>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}
