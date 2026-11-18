export type ValidationResult<T> =
  | { success: true; data: T }
  | { success: false; errors: Record<string, string> };

/** Mismos PIN débiles que el núcleo (`WEAK_PINS` en pos-core). */
const WEAK_PINS = ["0000", "1111", "2222", "3333", "4444", "5555", "6666", "7777", "8888", "9999", "1234", "4321", "1212", "2580", "0123"];

/** R50: el PIN tiene exactamente 4 dígitos y no puede ser uno obvio. */
export function validatePin(pin: string): { valid: boolean; error?: string } {
  const trimmed = pin.trim();
  if (!/^\d{4}$/.test(trimmed)) {
    return { valid: false, error: "El PIN debe tener exactamente 4 números." };
  }
  if (WEAK_PINS.includes(trimmed)) {
    return { valid: false, error: "Ese PIN es demasiado obvio. Elija uno que no sea fácil de adivinar." };
  }
  return { valid: true };
}

export function validateSetup(input: {
  businessName: string;
  ownerName: string;
  pin: string;
}): ValidationResult<{ businessName: string; ownerName: string; pin: string }> {
  const errors: Record<string, string> = {};

  const bName = input.businessName.trim();
  if (!bName) {
    errors.businessName = "Escriba el nombre de su negocio.";
  } else if (bName.length < 2) {
    errors.businessName = "El nombre del negocio debe tener al menos 2 caracteres.";
  }

  const oName = input.ownerName.trim();
  if (!oName) {
    errors.ownerName = "Escriba su nombre completo.";
  } else if (oName.length < 2) {
    errors.ownerName = "El nombre debe tener al menos 2 caracteres.";
  }

  const pinVal = validatePin(input.pin);
  if (!pinVal.valid && pinVal.error) {
    errors.pin = pinVal.error;
  }

  if (Object.keys(errors).length > 0) {
    return { success: false, errors };
  }

  return {
    success: true,
    data: {
      businessName: bName,
      ownerName: oName,
      pin: input.pin.trim(),
    },
  };
}
