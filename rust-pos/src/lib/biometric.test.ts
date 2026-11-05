import { beforeEach, describe, expect, it } from "vitest";
import {
  authenticateBiometric,
  getBiometricFailures,
  isBiometricEnabled,
  MAX_BIOMETRIC_FAILURES,
  recordBiometricFailure,
  resetBiometricFailures,
  setBiometricEnabled,
} from "./biometric";

describe("Servicio de Biometría (R59-R61, T4.6)", () => {
  const userId = "usr_test_123";
  const store = new Map<string, string>();

  beforeEach(() => {
    store.clear();
    (globalThis as unknown as { localStorage: Storage }).localStorage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => store.set(k, String(v)),
      removeItem: (k: string) => store.delete(k),
      clear: () => store.clear(),
      key: (i: number) => Array.from(store.keys())[i] ?? null,
      length: store.size,
    };
  });

  it("activa y desactiva la preferencia de huella por usuario", () => {
    expect(isBiometricEnabled(userId)).toBe(false);
    setBiometricEnabled(userId, true);
    expect(isBiometricEnabled(userId)).toBe(true);
    setBiometricEnabled(userId, false);
    expect(isBiometricEnabled(userId)).toBe(false);
  });

  it("cuenta fallos de huella y bloquea al llegar a 3", () => {
    expect(getBiometricFailures(userId)).toBe(0);

    const f1 = recordBiometricFailure(userId);
    expect(f1).toBe(1);

    const f2 = recordBiometricFailure(userId);
    expect(f2).toBe(2);

    const f3 = recordBiometricFailure(userId);
    expect(f3).toBe(3);
    expect(f3).toBe(MAX_BIOMETRIC_FAILURES);
  });

  it("limpia el contador de fallos cuando se resetea", () => {
    recordBiometricFailure(userId);
    recordBiometricFailure(userId);
    expect(getBiometricFailures(userId)).toBe(2);

    resetBiometricFailures(userId);
    expect(getBiometricFailures(userId)).toBe(0);
  });

  it("solicita PIN directamente si ya hay 3 intentos fallidos (R61)", async () => {
    recordBiometricFailure(userId);
    recordBiometricFailure(userId);
    recordBiometricFailure(userId);

    const result = await authenticateBiometric(userId, "Autorizar operación riesgosa");
    expect(result.success).toBe(false);
    expect(result.fallbackToPin).toBe(true);
    expect(result.error).toContain("3 intentos fallidos");
  });
});
