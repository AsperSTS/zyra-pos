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
import { api } from "../api";
import { cn } from "./ui";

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
  | "revoked";

type Look = {
  label: string;
  icon: LucideIcon;
  // Color del icono y del texto.
  tone: string;
  // Movimiento del icono: cada estado tiene el suyo.
  motion: string;
};

// Neutros (offline, away, unpaired, new_device): sin alarma, sin parpadeo.
// Error real (conn_error, sync_error, revoked): rojo y movimiento.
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
  revoked: { label: "Vuelve a emparejar", icon: KeyRound, tone: "text-hot-red", motion: "lk-blink-fast" },
};

/// Franja informativa del estado de conexión. Tocarla abre Ajustes.
export function LinkBar({ onOpen }: { onOpen: () => void }) {
  const [link, setLink] = useState<{ state: LinkState; detail: string }>({
    state: "offline",
    detail: "",
  });

  useEffect(() => {
    void api.linkState().then((current) => setLink(current as typeof link));
    const unlisten = listen<{ state: LinkState; detail: string }>(
      "link-status",
      (event) => setLink(event.payload),
    );
    return () => {
      void unlisten.then((stop) => stop());
    };
    // Solo al montar: el listener recibe los cambios después.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const look = LOOK[link.state] ?? LOOK.offline;
  const Icon = look.icon;

  return (
    <button
      onClick={onOpen}
      className="flex w-full items-center gap-2 border-b border-line bg-surface px-3 py-1.5 text-left"
      aria-label={`Estado: ${look.label}`}
    >
      <Icon size={14} strokeWidth={2.6} className={cn("shrink-0", look.tone, look.motion)} aria-hidden="true" />
      <span className={cn("shrink-0 text-[11px] font-bold", look.tone)}>{look.label}</span>
      {link.detail && (
        <span className="min-w-0 flex-1 truncate text-[11px] text-paper/50">· {link.detail}</span>
      )}
    </button>
  );
}
