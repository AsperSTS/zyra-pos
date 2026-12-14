import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  Coins,
  HandCoins,
  Info,
  Layers,
  Package,
  ShoppingCart,
  Wallet,
  X,
} from "lucide-react";
import { cn } from "./ui";

export type Activity = {
  kind: string;
  tone: "ok" | "info" | "warn" | "error";
  title: string;
  detail: string;
  at: number;
};

const ICONS: Record<string, typeof Info> = {
  inventory: Package,
  sale: ShoppingCart,
  cash: Wallet,
  payment: Coins,
  loan: HandCoins,
  batch: Layers,
  error: AlertTriangle,
  apagon: AlertTriangle,
};

// Colores sólidos: el aviso se distingue de un vistazo.
const TONES: Record<Activity["tone"], string> = {
  ok: "bg-hot-lime text-ink",
  info: "bg-hot-cyan text-ink",
  warn: "bg-hot-amber text-ink",
  error: "bg-hot-red text-paper",
};

const MAX_VISIBLE = 3;

/// Avisos de cambios importantes. Llegan solo los que afectan al negocio o
/// son errores graves; el resto se ve en el estado de conexión.
export function ActivityToasts() {
  const [items, setItems] = useState<(Activity & { id: number })[]>([]);

  useEffect(() => {
    let counter = 0;
    const unlisten = listen<Activity>("activity", (event) => {
      const id = ++counter;
      const item = { ...event.payload, id };
      setItems((current) => [item, ...current].slice(0, MAX_VISIBLE));
      // Los errores se quedan más tiempo para que alcance a leerse.
      const ms = item.tone === "error" ? 8000 : 4500;
      window.setTimeout(() => {
        setItems((current) => current.filter((entry) => entry.id !== id));
      }, ms);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  if (items.length === 0) return null;

  return (
    <div className="pointer-events-none fixed inset-x-3 top-[calc(env(safe-area-inset-top)+8px)] z-50 mx-auto flex max-w-[30.8rem] flex-col gap-2 md:bottom-6 md:left-[15rem] md:right-auto md:top-auto md:mx-0">
      {items.map((item) => {
        const Icon = ICONS[item.kind] ?? Info;
        return (
          <div
            key={item.id}
            role="status"
            className={cn(
              "toast-in pointer-events-auto flex items-start gap-3 rounded-2xl px-4 py-[1.05rem] shadow-2xl ring-2 ring-ink/30",
              TONES[item.tone],
            )}
          >
            <Icon size={22} strokeWidth={2.6} className="mt-0.5 shrink-0" aria-hidden="true" />
            <div className="min-w-0 flex-1">
              <div className="text-[14px] font-extrabold leading-snug">
                {item.title}
              </div>
              {item.detail && (
                <div className="mt-0.5 text-[12px] font-semibold opacity-80">{item.detail}</div>
              )}
            </div>
            <button
              onClick={() =>
                setItems((current) => current.filter((entry) => entry.id !== item.id))
              }
              className="grid h-7 w-7 shrink-0 place-items-center rounded-full bg-ink/15 hover:bg-ink/25"
              aria-label="Cerrar aviso"
            >
              <X size={14} strokeWidth={2.6} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
