import type { OrderDetail } from "../bindings/OrderDetail";
import type { OrderItem } from "../bindings/OrderItem";
import type { OrderDeposit } from "../bindings/OrderDeposit";
import type { CreateOrderInput } from "../bindings/CreateOrderInput";
import type { AddDepositInput } from "../bindings/AddDepositInput";
import type { DeliverOrderInput } from "../bindings/DeliverOrderInput";
import type { CancelOrderInput } from "../bindings/CancelOrderInput";
import type { OrderItemInput } from "../bindings/OrderItemInput";
import type { OrderPaymentPartInput } from "../bindings/OrderPaymentPartInput";
import type { PromotionItem } from "../bindings/PromotionItem";
import type { CreatePromotionInput } from "../bindings/CreatePromotionInput";
import type { EndPromotionInput } from "../bindings/EndPromotionInput";
import type { SetCustomerPriceInput } from "../bindings/SetCustomerPriceInput";
import type { PrinterSettings } from "../bindings/PrinterSettings";
import type { PrinterResult } from "../bindings/PrinterResult";
import type { GenerateLabelsInput } from "../bindings/GenerateLabelsInput";
import type { GeneratedPdfResult } from "../bindings/GeneratedPdfResult";
import type { LabelLayout } from "../bindings/LabelLayout";
import type { LabelItem } from "../bindings/LabelItem";

export type ImportKind = "catalog" | "customers";

/** Filtro de `queries::StockFilter`; "" son los activos. */
export type InventoryFilter = "" | "bajo" | "sobregiro" | "inactivos";

export interface ImportTableInput {
  fileBase64: string;
  fileName: string;
  kind: ImportKind;
  mapping?: Record<string, number>;
}

export interface ImportRowError {
  line: number;
  message: string;
}

export interface ImportTablePreview {
  headers: string[];
  mapping: Record<string, number>;
  preview: { total: number; valid: unknown[]; errors: ImportRowError[] };
}

export interface ImportTableReport {
  created: number;
  updated: number;
  failed: ImportRowError[];
}

export type DriveFrequency = "daily" | "weekly" | "monthly";

export interface DriveStatus {
  hasClient: boolean;
  connected: boolean;
  enabled: boolean;
  frequency: DriveFrequency;
  lastBackupMs: number | null;
}

export interface DriveConfigInput {
  clientId: string;
  clientSecret: string;
  frequency: DriveFrequency;
  enabled: boolean;
}

export type {
  OrderDetail,
  OrderItem,
  OrderDeposit,
  CreateOrderInput,
  AddDepositInput,
  DeliverOrderInput,
  CancelOrderInput,
  OrderItemInput,
  OrderPaymentPartInput,
  PromotionItem,
  CreatePromotionInput,
  EndPromotionInput,
  SetCustomerPriceInput,
  PrinterSettings,
  PrinterResult,
  GenerateLabelsInput,
  GeneratedPdfResult,
  LabelLayout,
  LabelItem,
};

export type ProductInput = {
  id?: string | null;
  barcode?: string | null;
  internalCode?: string | null;
  name: string;
  category?: string;
  priceCents: number;
  costCents?: number | null;
  unit?: string;
  stockMinMilli?: number;
  active?: boolean;
  barcodes?: { barcode: string; label: string }[];
  initialStockMilli?: number;
};

export type PaymentPart = {
  method: string;
  amountCents: number;
  reference?: string | null;
};

export type SaleInput = {
  items: {
    productId?: string | null;
    code?: string | null;
    name?: string | null;
    qtyMilli: number;
    unitPriceCents: number;
    discountCents?: number;
    /** Obligatorio cuando el precio no es el de lista (R25). */
    priceOverrideReason?: string | null;
  }[];
  paymentMethod: string;
  paidCents?: number;
  payments?: PaymentPart[];
  customerId?: string | null;
  discountCents?: number;
  note?: string;
};

export type CustomerInput = {
  id?: string | null;
  name: string;
  phone?: string;
  note?: string;
  taxId?: string | null;
  taxName?: string | null;
  taxZip?: string | null;
  taxRegime?: string | null;
};


/** Si el teléfono tiene sensor, si el usuario lo activó aquí y si el sensor quedó bloqueado por fallos. */
export interface BiometricStatus {
  available: boolean;
  enabled: boolean;
  locked: boolean;
  /** Hardware del equipo: "faceId", "touchId" o "ninguno". */
  kind: "faceId" | "touchId" | "ninguno";
}

/** Nombre del sensor para la pantalla: "Face ID", o "huella" en los demás casos. */
export function sensorName(kind: BiometricStatus["kind"]): string {
  return kind === "faceId" ? "Face ID" : "huella";
}

/** Una caja abierta, tal como la devuelve `combined_cash_status`. */
export interface CashBox {
  device_id: string;
  /** Nombre legible del equipo; el id interno no se muestra. */
  device_name: string;
  opened_at: number;
  opening_cents: number;
  expected_cents: number;
}

export interface CombinedCashStatus {
  open_boxes_count: number;
  total_expected_cents: number;
  total_opening_cents: number;
  boxes: CashBox[];
}

export interface SaleForReturnItem {
  id: string;
  product_id?: string | null;
  name: string;
  qty_milli: number;
  available_qty_milli: number;
  unit_price_cents: number;
  paid_cents: number;
  available_cents: number;
}

/** Venta lista para devolver, con lo que todavía se puede devolver por línea. */
export interface SaleForReturn {
  id: string;
  folio: string;
  created_at: number;
  total_cents: number;
  refunded_total_cents: number;
  remaining_cents: number;
  payment_method: string;
  customer_id?: string | null;
  customer_name: string;
  items: SaleForReturnItem[];
}

/** Forma exacta de `queries::returns::sale_for_return` (camelCase, renglones en `lines`). */
export interface RawSaleForReturn {
  saleId: string;
  folio: string;
  createdAt: number;
  totalCents: number;
  paymentMethod: string;
  customerId?: string | null;
  customerName: string;
  refundedTotalCents: number;
  lines: Array<{
    saleItemId: string;
    productId?: string | null;
    name: string;
    qtyMilli: number;
    availableQtyMilli: number;
    unitPriceCents: number;
    paidCents: number;
    availableAmountCents: number;
  }>;
}

/** Convierte la venta para devolución del núcleo a la forma que usa la pantalla. */
export function toSaleForReturn(raw: RawSaleForReturn): SaleForReturn {
  return {
    id: raw.saleId,
    folio: raw.folio,
    created_at: raw.createdAt,
    total_cents: raw.totalCents,
    refunded_total_cents: raw.refundedTotalCents,
    remaining_cents: Math.max(0, raw.totalCents - raw.refundedTotalCents),
    payment_method: raw.paymentMethod,
    customer_id: raw.customerId ?? null,
    customer_name: raw.customerName,
    items: raw.lines.map((l) => ({
      id: l.saleItemId,
      product_id: l.productId ?? null,
      name: l.name,
      qty_milli: l.qtyMilli,
      available_qty_milli: l.availableQtyMilli,
      unit_price_cents: l.unitPriceCents,
      paid_cents: l.paidCents,
      available_cents: l.availableAmountCents,
    })),
  };
}

/** Cierre de caja del historial. */
export interface CashClose {
  session_id: string;
  device_id: string;
  opened_at: number;
  closed_at: number;
  opening_cents: number;
  declared_cents?: number | null;
  expected_cents?: number | null;
  difference_cents?: number | null;
  note?: string | null;
}

/** Equipo en cuarentena esperando decisión del dueño (R62). */
export interface QuarantineItem {
  quarantine_id: string;
  device_id: string;
  device_name: string;
  reason: string;
  quarantined_at: number;
  status: string;
  resolution_note?: string | null;
}

/** Devolución del historial. El backend la manda en camelCase. */
export interface RefundRow {
  refundId: string;
  saleId: string;
  folio: string;
  amountCents: number;
  method: string;
  note: string;
  createdAt: number;
  deviceId: string;
}

export interface QuoteLineResult {
  productId?: string | null;
  code?: string | null;
  name?: string | null;
  unit: string;
  qtyMilli: number;
  unitPriceCents: number;
  grossCents: number;
  discountCents: number;
  subtotalCents: number;
  promoId?: string | null;
  promoName?: string | null;
  promoKind?: string | null;
  cartDiscountAllocatedCents: number;
  netCents: number;
}

export interface QuoteCartResponse {
  lines: QuoteLineResult[];
  grossCents: number;
  lineDiscountCents: number;
  cartDiscountCents: number;
  totalDiscountCents: number;
  subtotalCents: number;
  totalCents: number;
}
