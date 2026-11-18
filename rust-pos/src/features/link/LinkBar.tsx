import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  CircleCheck,
  KeyRound,
  Loader2,
  Moon,
  QrCode,
  Radar,
  RefreshCw,
  Smartphone,
  Unlink,
  Unplug,
  Upload,
  WifiOff,
  type LucideIcon,
} from "lucide-react";
import { api } from "../../api";
import { cn } from "../../components/ui";

export type LinkState =
  | "unpaired"
  | "offline"
  | "away"
  | "new_device"
  | "searching"
  | "pairing"
  | "connecting"
  | "syncing"
  | "connected"
  | "pending"
  | "conn_error"
  | "sync_error"
  | "revoked"
  | "apagon";

type Look = {
  label: string;
  icon: LucideIcon;
  tone: string;
  motion: string;
};

const LOOK: Record<LinkState, Look> = {
  connected: { label: "Conectado", icon: CircleCheck, tone: "text-hot-lime", motion: "lk-pop" },
  searching: { label: "Buscando equipos", icon: Radar, tone: "text-hot-cyan", motion: "lk-blink" },
  connecting: { label: "Conectando", icon: Loader2, tone: "text-hot-cyan", motion: "animate-spin" },
  syncing: {
    label: "Sincronizando",
    icon: RefreshCw,
    tone: "text-hot-cyan",
    motion: "animate-spin [animation-duration:1.2s]",
  },
  pairing: { label: "Emparejando", icon: QrCode, tone: "text-hot-amber", motion: "lk-blink" },
  pending: { label: "Cambios pendientes", icon: Upload, tone: "text-hot-amber", motion: "lk-blink" },
  unpaired: { label: "Sin pareja", icon: Unlink, tone: "text-muted", motion: "" },
  offline: { label: "Sin WiFi", icon: WifiOff, tone: "text-muted", motion: "" },
  away: { label: "Equipo fuera de línea", icon: Moon, tone: "text-muted", motion: "" },
  new_device: { label: "Equipo nuevo cerca", icon: Smartphone, tone: "text-hot-cyan", motion: "lk-blink" },
  conn_error: { label: "Error de conexión", icon: Unplug, tone: "text-hot-red", motion: "lk-blink" },
  sync_error: { label: "Error de sincronización", icon: AlertTriangle, tone: "text-hot-red", motion: "lk-shake" },
  revoked: { label: "Vuelva a emparejar", icon: KeyRound, tone: "text-hot-red", motion: "lk-blink-fast" },
  apagon: { label: "Modo apagón", icon: AlertTriangle, tone: "text-hot-amber", motion: "lk-blink" },
};

/** Estados con un problema que explicar: en el teléfono conservan su detalle. */
const PROBLEMS = new Set<LinkState>(["conn_error", "sync_error", "revoked", "apagon"]);

export function formatLastSync(lastMs: number | null, now: number = Date.now()): { text: string; isWarning: boolean } {
  if (!lastMs) return { text: "Sin sincronización", isWarning: false };
  const diffMs = Math.max(0, now - lastMs);
  const diffHours = diffMs / (1000 * 60 * 60);
  if (diffHours >= 24) {
    const hours = Math.floor(diffHours);
    return { text: `Última sincronización: hace ${hours} h`, isWarning: true };
  }
  if (diffHours >= 1) {
    const hours = Math.floor(diffHours);
    return { text: `Última sincronización: hace ${hours} h`, isWarning: false };
  }
  const diffMin = Math.floor(diffMs / (1000 * 60));
  if (diffMin >= 1) {
    return { text: `Última sincronización: hace ${diffMin} min`, isWarning: false };
  }
  return { text: "Última sincronización: hace un momento", isWarning: false };
}

/// Franja informativa del estado de conexión. Tocarla abre Ajustes.
export function LinkBar({ onOpen }: { onOpen: () => void }) {
  const [link, setLink] = useState<{ state: LinkState; detail: string }>({
    state: "offline",
    detail: "",
  });
  const [lastSync, setLastSync] = useState<number | null>(() => {
    const saved = localStorage.getItem("zyra_last_sync_ms");
    return saved ? Number(saved) : null;
  });

  useEffect(() => {
    void api.linkState().then((current) => setLink(current as typeof link));
    const unlistenLink = listen<{ state: LinkState; detail: string }>(
      "link-status",
      (event) => setLink(event.payload),
    );
    const unlistenSync = listen("sync-finished", () => {
      const now = Date.now();
      setLastSync(now);
      localStorage.setItem("zyra_last_sync_ms", String(now));
    });

    return () => {
      void unlistenLink.then((stop) => stop());
      void unlistenSync.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (link.state !== "apagon") return;
    const timer = window.setInterval(() => {
      void api.triggerSyncAll();
    }, 60_000);
    return () => window.clearInterval(timer);
  }, [link.state]);

  const look = LOOK[link.state] ?? LOOK.offline;
  const Icon = look.icon;
  const syncInfo = formatLastSync(lastSync);

  return (
    // Franja superior oscura en ambos temas (marca): con la barra lateral forma un marco oscuro y
    // macOS tiñe su barra de título con este color. `dark` hace que sus tonos se lean sobre ella.
    <div className="dark flex w-full flex-col">
      {link.state === "apagon" && (
        <div className="flex w-full items-center gap-2 border-b border-warn/40 bg-warn/20 px-3 py-1.5 text-xs font-semibold text-warn">
          <AlertTriangle size={14} className="shrink-0" />
          <span>Sin conexión con la PC — guardando ventas en este teléfono (reintento cada 60 s)</span>
        </div>
      )}
      <button
        onClick={onOpen}
        className="flex w-full items-center gap-2 border-b border-rail-line bg-rail px-3 py-1.5 text-left text-paper"
        aria-label={`Estado: ${look.label}`}
      >
        <Icon size={14} strokeWidth={2.6} className={cn("shrink-0", look.tone, look.motion)} aria-hidden="true" />
        <span className={cn("shrink-0 text-[13px] font-bold md:text-xs", look.tone)}>{look.label}</span>
        {/* Teléfono: solo el estado, salvo que haya un problema que explicar. */}
        {link.detail && (
          <span className={cn("min-w-0 flex-1 truncate text-xs text-muted", !PROBLEMS.has(link.state) && "hidden md:inline")}>· {link.detail}</span>
        )}
        {syncInfo.isWarning ? (
          <div className="ml-auto flex shrink-0 items-center gap-1.5 rounded-lg border border-warn/30 bg-warn/15 px-2 py-0.5 text-xs font-semibold text-warn">
            <AlertTriangle size={12} />
            <span>{syncInfo.text} (&gt;24h)</span>
          </div>
        ) : (
          <span className="ml-auto hidden shrink-0 text-xs text-muted md:inline">{syncInfo.text}</span>
        )}
      </button>
    </div>
  );
}
