import { invoke } from "@tauri-apps/api/core";

export class AppError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "AppError";
    this.code = code;
    Object.setPrototypeOf(this, AppError.prototype);
  }
}

type SessionExpiredListener = () => void;
const sessionExpiredListeners = new Set<SessionExpiredListener>();

/** Avisa cuando el backend rechaza una acción por sesión vencida. Devuelve la función para dejar de escuchar. */
export function onSessionExpired(listener: SessionExpiredListener): () => void {
  sessionExpiredListeners.add(listener);
  return () => {
    sessionExpiredListeners.delete(listener);
  };
}

/** Convierte cualquier error de `invoke` en un `AppError` con código estable. */
function toAppError(raw: unknown): AppError {
  if (raw instanceof AppError) {
    return raw;
  }
  if (typeof raw === "object" && raw !== null && "code" in raw && "message" in raw) {
    const err = raw as { code: unknown; message: unknown };
    return new AppError(
      typeof err.code === "string" ? err.code : "unknown_error",
      typeof err.message === "string" ? err.message : String(raw),
    );
  }
  if (typeof raw === "string") {
    return new AppError(codeFromMessage(raw), raw);
  }
  return new AppError("unknown_error", String(raw));
}

function codeFromMessage(message: string): string {
  const s = message.toLowerCase();
  if (s.includes("permission") || s.includes("permiso")) return "permission_denied";
  if (s.includes("caja cerrada") || s.includes("abra la caja")) return "cash_closed";
  if (s.includes("no alcanza") || s.includes("insuficiente")) return "insufficient_cash";
  if (s.includes("expirad")) return "session_expired";
  if (s.includes("step_up") || s.includes("pin")) return "step_up_required";
  if (s.includes("no encontrado") || s.includes("no existe")) return "not_found";
  if (s.includes("bloqueada")) return "account_locked";
  return "unknown_error";
}

export async function call<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (raw: unknown) {
    const error = toAppError(raw);
    if (error.code === "session_expired") {
      sessionExpiredListeners.forEach((listener) => listener());
    }
    throw error;
  }
}
