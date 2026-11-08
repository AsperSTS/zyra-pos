import { describe, expect, it, vi, beforeEach } from "vitest";
import { AppError, call, onSessionExpired } from "./client";
import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

describe("API client y AppError (T3.2)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("call resuelve con los datos de invoke cuando tiene éxito", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ status: "ok" });
    const res = await call<{ status: string }>("test_cmd", { foo: "bar" });
    expect(res).toEqual({ status: "ok" });
    expect(invoke).toHaveBeenCalledWith("test_cmd", { foo: "bar" });
  });

  it("call captura error estructurado de Tauri y lanza AppError con code y message", async () => {
    vi.mocked(invoke).mockRejectedValueOnce({
      code: "permission_denied",
      message: "El rol Cajero no tiene permiso para 'editar_producto'.",
    });

    try {
      await call("edit_product");
      expect.fail("debió fallar");
    } catch (err) {
      expect(err).toBeInstanceOf(AppError);
      const appErr = err as AppError;
      expect(appErr.code).toBe("permission_denied");
      expect(appErr.message).toBe(
        "El rol Cajero no tiene permiso para 'editar_producto'.",
      );
    }
  });

  it("call maneja error string de caja cerrada asignando code cash_closed", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("No hay una caja cerrada o abierta.");
    try {
      await call("create_sale");
      expect.fail("debió fallar");
    } catch (err) {
      expect(err).toBeInstanceOf(AppError);
      expect((err as AppError).code).toBe("cash_closed");
    }
  });

  it("call maneja error string de efectivo insuficiente asignando code insufficient_cash", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("El efectivo recibido no alcanza.");
    try {
      await call("create_sale");
      expect.fail("debió fallar");
    } catch (err) {
      expect(err).toBeInstanceOf(AppError);
      expect((err as AppError).code).toBe("insufficient_cash");
    }
  });

  it("AppError cumple con la jerarquía estándar de Error de JavaScript", () => {
    const err = new AppError("custom_code", "mensaje");
    expect(err).toBeInstanceOf(Error);
    expect(err).toBeInstanceOf(AppError);
    expect(err.name).toBe("AppError");
    expect(err.code).toBe("custom_code");
    expect(err.message).toBe("mensaje");
  });

  it("avisa a quien escucha cuando la sesión venció y deja de avisar al darse de baja", async () => {
    const aviso = vi.fn();
    const baja = onSessionExpired(aviso);
    vi.mocked(invoke).mockRejectedValueOnce({
      code: "session_expired",
      message: "La sesión ha expirado por inactividad.",
    });
    await expect(call("create_sale")).rejects.toBeInstanceOf(AppError);
    expect(aviso).toHaveBeenCalledTimes(1);

    baja();
    vi.mocked(invoke).mockRejectedValueOnce({
      code: "session_expired",
      message: "La sesión ha expirado por inactividad.",
    });
    await expect(call("create_sale")).rejects.toBeInstanceOf(AppError);
    expect(aviso).toHaveBeenCalledTimes(1);
  });

  it("otros errores no disparan el aviso de sesión vencida", async () => {
    const aviso = vi.fn();
    const baja = onSessionExpired(aviso);
    vi.mocked(invoke).mockRejectedValueOnce("No hay una caja cerrada o abierta.");
    await expect(call("create_sale")).rejects.toBeInstanceOf(AppError);
    expect(aviso).not.toHaveBeenCalled();
    baja();
  });
});
