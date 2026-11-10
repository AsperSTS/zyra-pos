import { invoke } from "@tauri-apps/api/core";

export class AppError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "AppError";
    this.code = code;
    Object.setPrototypeOf(this, AppError.prototype);
  }

  /** La UI muestra `String(error)`: el cajero ve solo el mensaje, sin "AppError:". */
  override toString(): string {
    return this.message;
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

type StepUpHandler = () => Promise<boolean>;
let stepUpHandler: StepUpHandler | null = null;

/**
 * Registra quién pide el PIN o la huella cuando una acción riesgosa lo exige (R60).
 * Si devuelve `true`, la acción se reintenta una vez; con `false`, el error llega a quien llamó.
 */
export function setStepUpHandler(handler: StepUpHandler | null): void {
  stepUpHandler = handler;
}

/** Huellas de mensajes de la base o del sistema que el cajero no debe ver tal cual. */
const TECHNICAL = /sqlite|rusqlite|database|no such (table|column)|constraint|serde|missing field|unknown field|invalid type|invalid value|invalid args|for command|deserializ|panick|poison|mutex|unwrap|stack|json|syntax error|\bnull\b|undefined|typeerror|\bat \w+::/i;

/** Texto para mostrar: los mensajes técnicos se cambian por uno claro y el original queda en la consola. */
export function friendlyMessage(message: string): string {
  if (!TECHNICAL.test(message)) return message;
  console.error("Detalle técnico:", message);
  return "Ocurrió un problema inesperado. Intente de nuevo; si sigue, avise al dueño.";
}

/** Convierte cualquier error de `invoke` en un `AppError` con código estable. */
function toAppError(raw: unknown): AppError {
  const error = rawToAppError(raw);
  const message = friendlyMessage(error.message);
  return message === error.message ? error : new AppError(error.code, message);
}

function rawToAppError(raw: unknown): AppError {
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
  if (s.includes("step_up") || s.includes("reautenticaci")) return "step_up_required";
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
    if (error.code === "step_up_required" && stepUpHandler && (await stepUpHandler())) {
      return retry<T>(cmd, args);
    }
    throw error;
  }
}

/** Segundo intento tras reautenticar. No vuelve a pedir PIN: si falla otra vez, el error se muestra. */
async function retry<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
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
