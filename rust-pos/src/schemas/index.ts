import { z } from "zod";
import { validatePin } from "../lib/validation";

/** Resultado uniforme para los formularios: el primer error y el error de cada campo. */
export type SafeParseResult<T> =
  | { success: true; data: T }
  | { success: false; error: string; errors: Record<string, string> };

/** Envuelve un esquema de zod conservando la forma de resultado que usan las pantallas. */
function form<S extends z.ZodType>(schema: S) {
  return {
    safeParse(input: z.input<S>): SafeParseResult<z.output<S>> {
      const parsed = schema.safeParse(input);
      if (parsed.success) return { success: true, data: parsed.data };
      const errors: Record<string, string> = {};
      for (const issue of parsed.error.issues) {
        const key = String(issue.path[0] ?? "form");
        errors[key] ??= issue.message;
      }
      const error = Object.values(errors)[0] ?? "Datos inválidos.";
      return { success: false, error, errors };
    },
  };
}

/** Entero (centavos o milésimas); cualquier otro tipo recibe el mismo mensaje. */
const whole = (message: string) => z.number({ error: message }).int(message);
const positive = (message: string) => whole(message).positive(message);
const notNegative = (message: string) => whole(message).min(0, message);
const text = (message: string) => z.string().trim().min(1, message);
const filled = (message: string) => z.string().refine((s) => s.trim() !== "", message);

const productShape = z.object({
  name: text("Escribe el nombre del producto."),
  priceCents: positive("Escribe un precio mayor que cero."),
  costCents: notNegative("El costo unitario no puede ser negativo.").nullish(),
  stockMinMilli: notNegative("El stock mínimo no puede ser negativo.").optional(),
  initialStockMilli: notNegative("El stock inicial no puede ser negativo.").optional(),
  unit: z.string().optional(),
});
export type ProductFormInput = z.input<typeof productShape>;
export const productSchema = form(productShape);

const customerShape = z.object({
  name: text("Escribe el nombre del cliente."),
  phone: z.string().optional(),
  taxId: z.string().nullish(),
  taxZip: z
    .string()
    .nullish()
    .refine((z5) => !z5 || z5.trim() === "" || /^\d{5}$/.test(z5.trim()), "El código postal fiscal debe tener 5 dígitos."),
});
export type CustomerFormInput = z.input<typeof customerShape>;
export const customerSchema = form(customerShape);

const openCashShape = z.object({
  openingCents: notNegative("El fondo inicial no puede ser negativo."),
  note: z.string().optional(),
});
export type OpenCashFormInput = z.input<typeof openCashShape>;
export const openCashSchema = form(openCashShape);

const cashMoveShape = z.object({
  kind: z.enum(["in", "out"]),
  amountCents: positive("Indica un monto mayor que cero."),
  reason: text("El motivo es obligatorio (R39)."),
});
export type CashMoveFormInput = z.input<typeof cashMoveShape>;
export const cashMoveSchema = form(cashMoveShape);

const stockReceiveShape = z
  .object({
    productId: filled("Seleccione un producto válido."),
    qtyMilli: positive("La cantidad debe ser mayor a cero."),
    unitCostCents: notNegative("El costo no puede ser negativo.").nullish(),
    priceStrategy: z.enum(["KEEP", "NEW_ONLY", "ALL"]),
    newPriceCents: z.number().nullish(),
  })
  .superRefine((v, ctx) => {
    const price = v.newPriceCents;
    if (v.priceStrategy !== "KEEP" && (price == null || !Number.isInteger(price) || price <= 0)) {
      ctx.addIssue({ code: "custom", path: ["newPriceCents"], message: "Indica el nuevo precio de venta mayor a cero." });
    }
  });
export type StockReceiveFormInput = z.input<typeof stockReceiveShape>;
export const stockReceiveSchema = form(stockReceiveShape);

const paymentShape = z.object({
  customerId: filled("Seleccione un cliente."),
  amountCents: positive("Escribe un monto mayor que cero."),
  method: filled("Seleccione un método de pago."),
});
export type PaymentFormInput = z.input<typeof paymentShape>;
export const paymentSchema = form(paymentShape);

const setupShape = z.object({
  businessName: z.string().trim().min(2, "El nombre del negocio debe tener al menos 2 caracteres."),
  ownerName: z.string().trim().min(2, "El nombre debe tener al menos 2 caracteres."),
  pin: z
    .string()
    .trim()
    .superRefine((pin, ctx) => {
      const check = validatePin(pin);
      if (!check.valid) ctx.addIssue({ code: "custom", message: check.error ?? "PIN no válido." });
    }),
});
export type SetupFormInput = z.input<typeof setupShape>;
export const setupSchema = form(setupShape);

// ── Respaldo en Google Drive (T7.5) ─────────────────────────────────────

const driveConfigShape = z.object({
  clientId: z.string().trim().min(10, "Pega el ID de cliente de Google completo."),
  clientSecret: text("Pega el secreto de cliente de Google."),
  frequency: z.enum(["daily", "weekly", "monthly"], { error: "Elige la frecuencia del respaldo." }),
  enabled: z.boolean(),
});
export type DriveConfigFormInput = z.input<typeof driveConfigShape>;
export const driveConfigSchema = form(driveConfigShape);

// ── Importación por CSV o Excel (T7.8) ──────────────────────────────────

const REQUIRED_COLUMNS = { catalog: ["name", "price"], customers: ["name"] } as const;

const importTableShape = z
  .object({
    fileName: z.string().regex(/\.(csv|txt|tsv|xlsx)$/i, "Usa un archivo .csv o .xlsx."),
    fileBase64: z.string().min(1, "El archivo está vacío."),
    kind: z.enum(["catalog", "customers"]),
    mapping: z.record(z.string(), z.number().int().min(0)).optional(),
  })
  .superRefine((v, ctx) => {
    if (!v.mapping) return;
    const missing = REQUIRED_COLUMNS[v.kind].filter((field) => v.mapping?.[field] === undefined);
    if (missing.length > 0) {
      ctx.addIssue({ code: "custom", path: ["mapping"], message: `Falta indicar la columna de: ${missing.join(", ")}.` });
    }
  });
export type ImportTableFormInput = z.input<typeof importTableShape>;
export const importTableSchema = form(importTableShape);
