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

export async function call<T>(
  cmd: string,
  args?: Record<string, unknown>
): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (raw: unknown) {
    if (raw instanceof AppError) {
      throw raw;
    }
    if (
      typeof raw === "object" &&
      raw !== null &&
      "code" in raw &&
      "message" in raw
    ) {
      const err = raw as { code: unknown; message: unknown };
      throw new AppError(
        typeof err.code === "string" ? err.code : "unknown_error",
        typeof err.message === "string" ? err.message : String(raw)
      );
    }
    if (typeof raw === "string") {
      let code = "unknown_error";
      const s = raw.toLowerCase();
      if (s.includes("permission") || s.includes("permiso")) {
        code = "permission_denied";
      } else if (s.includes("caja cerrada") || s.includes("abra la caja")) {
        code = "cash_closed";
      } else if (s.includes("no alcanza") || s.includes("insuficiente")) {
        code = "insufficient_cash";
      } else if (s.includes("expirad")) {
        code = "session_expired";
      } else if (s.includes("step_up") || s.includes("pin")) {
        code = "step_up_required";
      } else if (s.includes("no encontrado") || s.includes("no existe")) {
        code = "not_found";
      } else if (s.includes("bloqueada")) {
        code = "account_locked";
      }
      throw new AppError(code, raw);
    }
    throw new AppError("unknown_error", String(raw));
  }
}
