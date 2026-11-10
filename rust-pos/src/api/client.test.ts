import { describe, expect, it, vi, beforeEach } from "vitest";
import { AppError, call, friendlyMessage, onSessionExpired, setStepUpHandler } from "./client";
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

  it("cambia los mensajes técnicos por uno claro y deja intactos los de negocio", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    for (const technical of [
      "database error: no such table: sales",
      "missing field `qtyMilli` at line 1 column 20",
      "invalid args `input` for command `create_sale`: unknown field `x`",
      "TypeError: undefined is not an object",
      "UNIQUE constraint failed: products.barcode",
    ]) {
      expect(friendlyMessage(technical)).toContain("problema inesperado");
    }
    expect(spy).toHaveBeenCalled();
    for (const business of [
      "No hay una caja abierta. Abra la caja con el fondo inicial.",
      "El pago es menor al total: el efectivo recibido no alcanza.",
      "PIN incorrecto. Quedan 2 intentos.",
    ]) {
      expect(friendlyMessage(business)).toBe(business);
    }
    spy.mockRestore();
  });

  it("al convertirse a texto muestra solo el mensaje para el cajero", () => {
    expect(String(new AppError("cash_closed", "No hay una caja abierta."))).toBe("No hay una caja abierta.");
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

  it("al pedir reautenticación (R60) espera el PIN y reintenta la acción una vez", async () => {
    const pide = vi.fn().mockResolvedValue(true);
    setStepUpHandler(pide);
    vi.mocked(invoke)
      .mockRejectedValueOnce({ code: "step_up_required", message: "Operación riesgosa: reautenticación con PIN requerida." })
      .mockResolvedValueOnce({ ok: true });
    await expect(call("cancel_sale", { id: "v1" })).resolves.toEqual({ ok: true });
    expect(pide).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledTimes(2);
    setStepUpHandler(null);
  });

  it("si el usuario cancela la reautenticación, el error llega a la pantalla y no se reintenta", async () => {
    setStepUpHandler(vi.fn().mockResolvedValue(false));
    vi.mocked(invoke).mockRejectedValueOnce({ code: "step_up_required", message: "reautenticación requerida" });
    await expect(call("cancel_sale")).rejects.toMatchObject({ code: "step_up_required" });
    expect(invoke).toHaveBeenCalledTimes(1);
    setStepUpHandler(null);
  });

  it("si tras reautenticar la acción vuelve a fallar, no entra en un ciclo de PIN", async () => {
    const pide = vi.fn().mockResolvedValue(true);
    setStepUpHandler(pide);
    vi.mocked(invoke)
      .mockRejectedValueOnce({ code: "step_up_required", message: "reautenticación requerida" })
      .mockRejectedValueOnce({ code: "step_up_required", message: "reautenticación requerida" });
    await expect(call("cancel_sale")).rejects.toMatchObject({ code: "step_up_required" });
    expect(pide).toHaveBeenCalledTimes(1);
    setStepUpHandler(null);
  });

  it("un texto de reautenticación sin código también se reconoce, pero un PIN incorrecto no la dispara", async () => {
    const pide = vi.fn().mockResolvedValue(false);
    setStepUpHandler(pide);
    vi.mocked(invoke).mockRejectedValueOnce("reautenticación requerida");
    await expect(call("cancel_sale")).rejects.toMatchObject({ code: "step_up_required" });
    vi.mocked(invoke).mockRejectedValueOnce("PIN incorrecto.");
    await expect(call("change_pin")).rejects.not.toMatchObject({ code: "step_up_required" });
    expect(pide).toHaveBeenCalledTimes(1);
    setStepUpHandler(null);
  });
});
