/**
 * Servicio de autenticación biométrica (huella/rostro) para dispositivos móviles (T4.6, R59-R61).
 * Soporta WebAuthn Platform Authenticator y fallback a PIN tras 3 fallos consecutivos.
 */

export const MAX_BIOMETRIC_FAILURES = 3;

function getStorage(): Storage | null {
  if (typeof window !== "undefined" && window.localStorage) return window.localStorage;
  if (typeof globalThis !== "undefined" && (globalThis as unknown as { localStorage?: Storage }).localStorage) {
    return (globalThis as unknown as { localStorage: Storage }).localStorage;
  }
  return null;
}

export async function checkBiometricSupport(): Promise<boolean> {
  if (typeof window === "undefined") return false;
  try {
    if (window.PublicKeyCredential && PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable) {
      return await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable();
    }
  } catch {
    return false;
  }
  return false;
}

export function isBiometricEnabled(userId: string): boolean {
  const storage = getStorage();
  if (!storage) return false;
  return storage.getItem(`zyra_bio_enabled_${userId}`) === "true";
}

export function setBiometricEnabled(userId: string, enabled: boolean): void {
  const storage = getStorage();
  if (!storage) return;
  if (enabled) {
    storage.setItem(`zyra_bio_enabled_${userId}`, "true");
  } else {
    storage.removeItem(`zyra_bio_enabled_${userId}`);
  }
}

export function getBiometricFailures(userId: string): number {
  const storage = getStorage();
  if (!storage) return 0;
  const count = storage.getItem(`zyra_bio_fail_${userId}`);
  return count ? Number(count) : 0;
}

export function recordBiometricFailure(userId: string): number {
  const current = getBiometricFailures(userId) + 1;
  const storage = getStorage();
  if (storage) {
    storage.setItem(`zyra_bio_fail_${userId}`, String(current));
  }
  return current;
}

export function resetBiometricFailures(userId: string): void {
  const storage = getStorage();
  if (storage) {
    storage.removeItem(`zyra_bio_fail_${userId}`);
  }
}

export async function authenticateBiometric(
  userId: string,
  _reason = "Confirmar identidad",
): Promise<{ success: boolean; fallbackToPin: boolean; error?: string }> {
  const failures = getBiometricFailures(userId);
  if (failures >= MAX_BIOMETRIC_FAILURES) {
    return {
      success: false,
      fallbackToPin: true,
      error: "Huella bloqueada tras 3 intentos fallidos. Ingrese su PIN.",
    };
  }

  const supported = await checkBiometricSupport();
  if (!supported) {
    return {
      success: false,
      fallbackToPin: true,
      error: "Este dispositivo no cuenta con sensor biométrico configurado.",
    };
  }

  try {
    // Si la plataforma tiene WebAuthn disponible
    const challenge = new Uint8Array(32);
    if (typeof crypto !== "undefined" && crypto.getRandomValues) {
      crypto.getRandomValues(challenge);
    }

    const credential = await navigator.credentials.get({
      publicKey: {
        challenge,
        timeout: 60000,
        userVerification: "required",
      },
    });

    if (credential) {
      resetBiometricFailures(userId);
      return { success: true, fallbackToPin: false };
    }
    throw new Error("No se obtuvo credencial biométrica");
  } catch (err) {
    const newFailures = recordBiometricFailure(userId);
    const locked = newFailures >= MAX_BIOMETRIC_FAILURES;
    return {
      success: false,
      fallbackToPin: true,
      error: locked
        ? "Huella bloqueada tras 3 intentos fallidos. Ingrese su PIN."
        : `Fallo de huella (${newFailures}/${MAX_BIOMETRIC_FAILURES}). Reintente o use PIN.`,
    };
  }
}
