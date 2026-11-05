export type ValidationResult<T> =
  | { success: true; data: T }
  | { success: false; errors: Record<string, string> };

export function validatePin(pin: string): { valid: boolean; error?: string } {
  const trimmed = pin.trim();
  if (trimmed.length < 4 || trimmed.length > 6) {
    return { valid: false, error: "El PIN debe tener entre 4 y 6 dígitos." };
  }
  if (!/^\d+$/.test(trimmed)) {
    return { valid: false, error: "El PIN solo puede contener números." };
  }
  const first = trimmed[0];
  if (trimmed.split("").every((c) => c === first)) {
    return { valid: false, error: "El PIN no puede tener todos los dígitos iguales." };
  }
  const asc = "0123456789";
  const desc = "9876543210";
  if (asc.includes(trimmed) || desc.includes(trimmed)) {
    return { valid: false, error: "El PIN no puede ser una secuencia consecutiva." };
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
