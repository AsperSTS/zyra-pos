import { validatePin } from "../lib/validation";

export type SafeParseResult<T> =
  | { success: true; data: T }
  | { success: false; error: string; errors: Record<string, string> };

function fail<T>(errors: Record<string, string>): SafeParseResult<T> {
  const firstError = Object.values(errors)[0] ?? "Datos inválidos.";
  return { success: false, error: firstError, errors };
}

function ok<T>(data: T): SafeParseResult<T> {
  return { success: true, data };
}

export interface ProductFormInput {
  name: string;
  priceCents: number;
  costCents?: number | null;
  stockMinMilli?: number;
  initialStockMilli?: number;
  unit?: string;
}

export const productSchema = {
  safeParse(input: ProductFormInput): SafeParseResult<ProductFormInput> {
    const errors: Record<string, string> = {};
    const name = input.name.trim();
    if (!name) {
      errors.name = "Escribe el nombre del producto.";
    }
    if (!Number.isInteger(input.priceCents) || input.priceCents <= 0) {
      errors.priceCents = "Escribe un precio mayor que cero.";
    }
    if (input.costCents != null && (!Number.isInteger(input.costCents) || input.costCents < 0)) {
      errors.costCents = "El costo unitario no puede ser negativo.";
    }
    if (input.stockMinMilli != null && (!Number.isInteger(input.stockMinMilli) || input.stockMinMilli < 0)) {
      errors.stockMinMilli = "El stock mínimo no puede ser negativo.";
    }
    if (input.initialStockMilli != null && (!Number.isInteger(input.initialStockMilli) || input.initialStockMilli < 0)) {
      errors.initialStockMilli = "El stock inicial no puede ser negativo.";
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok({ ...input, name });
  },
};

export interface CustomerFormInput {
  name: string;
  phone?: string;
  taxId?: string | null;
  taxZip?: string | null;
}

export const customerSchema = {
  safeParse(input: CustomerFormInput): SafeParseResult<CustomerFormInput> {
    const errors: Record<string, string> = {};
    const name = input.name.trim();
    if (!name) {
      errors.name = "Escribe el nombre del cliente.";
    }
    if (input.taxZip && input.taxZip.trim() !== "" && !/^\d{5}$/.test(input.taxZip.trim())) {
      errors.taxZip = "El código postal fiscal debe tener 5 dígitos.";
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok({ ...input, name });
  },
};

export interface OpenCashFormInput {
  openingCents: number;
  note?: string;
}

export const openCashSchema = {
  safeParse(input: OpenCashFormInput): SafeParseResult<OpenCashFormInput> {
    const errors: Record<string, string> = {};
    if (!Number.isInteger(input.openingCents) || input.openingCents < 0) {
      errors.openingCents = "El fondo inicial no puede ser negativo.";
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok(input);
  },
};

export interface CashMoveFormInput {
  kind: "in" | "out";
  amountCents: number;
  reason: string;
}

export const cashMoveSchema = {
  safeParse(input: CashMoveFormInput): SafeParseResult<CashMoveFormInput> {
    const errors: Record<string, string> = {};
    if (!Number.isInteger(input.amountCents) || input.amountCents <= 0) {
      errors.amountCents = "Indica un monto mayor que cero.";
    }
    if (!input.reason.trim()) {
      errors.reason = "El motivo es obligatorio (R39).";
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok({ ...input, reason: input.reason.trim() });
  },
};

export interface StockReceiveFormInput {
  productId: string;
  qtyMilli: number;
  unitCostCents?: number | null;
  priceStrategy: "KEEP" | "NEW_ONLY" | "ALL";
  newPriceCents?: number | null;
}

export const stockReceiveSchema = {
  safeParse(input: StockReceiveFormInput): SafeParseResult<StockReceiveFormInput> {
    const errors: Record<string, string> = {};
    if (!input.productId.trim()) {
      errors.productId = "Seleccione un producto válido.";
    }
    if (!Number.isInteger(input.qtyMilli) || input.qtyMilli <= 0) {
      errors.qtyMilli = "La cantidad debe ser mayor a cero.";
    }
    if (input.unitCostCents != null && (!Number.isInteger(input.unitCostCents) || input.unitCostCents < 0)) {
      errors.unitCostCents = "El costo no puede ser negativo.";
    }
    if (
      input.priceStrategy !== "KEEP" &&
      (input.newPriceCents == null || !Number.isInteger(input.newPriceCents) || input.newPriceCents <= 0)
    ) {
      errors.newPriceCents = "Indica el nuevo precio de venta mayor a cero.";
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok(input);
  },
};

export interface PaymentFormInput {
  customerId: string;
  amountCents: number;
  method: string;
}

export const paymentSchema = {
  safeParse(input: PaymentFormInput): SafeParseResult<PaymentFormInput> {
    const errors: Record<string, string> = {};
    if (!input.customerId.trim()) {
      errors.customerId = "Seleccione un cliente.";
    }
    if (!Number.isInteger(input.amountCents) || input.amountCents <= 0) {
      errors.amountCents = "Escribe un monto mayor que cero.";
    }
    if (!input.method.trim()) {
      errors.method = "Seleccione un método de pago.";
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok(input);
  },
};

export interface SetupFormInput {
  businessName: string;
  ownerName: string;
  pin: string;
}

export const setupSchema = {
  safeParse(input: SetupFormInput): SafeParseResult<SetupFormInput> {
    const errors: Record<string, string> = {};
    const businessName = input.businessName.trim();
    const ownerName = input.ownerName.trim();
    const pin = input.pin.trim();

    if (businessName.length < 2) {
      errors.businessName = "El nombre del negocio debe tener al menos 2 caracteres.";
    }
    if (ownerName.length < 2) {
      errors.ownerName = "El nombre debe tener al menos 2 caracteres.";
    }
    const pinCheck = validatePin(pin);
    if (!pinCheck.valid && pinCheck.error) {
      errors.pin = pinCheck.error;
    }
    if (Object.keys(errors).length > 0) return fail(errors);
    return ok({ businessName, ownerName, pin });
  },
};
