import { call, AppError } from "./api/client";
import type {
  AuthUser,
  Bootstrap,
  CashStatus,
  Customer,
  Loan,
  LoanDetail,
  LoanTotals,
  Product,
  Report,
  SaleDetail,
  SaleResult,
  SaleSummary,
  SetupBusinessInput,
  SyncResult,
  SyncStatus,
} from "./bindings";
import type { OrderDetail } from "./bindings/OrderDetail";
import type { OrderItem } from "./bindings/OrderItem";
import type { OrderDeposit } from "./bindings/OrderDeposit";
import type { CreateOrderInput } from "./bindings/CreateOrderInput";
import type { AddDepositInput } from "./bindings/AddDepositInput";
import type { DeliverOrderInput } from "./bindings/DeliverOrderInput";
import type { CancelOrderInput } from "./bindings/CancelOrderInput";
import type { OrderItemInput } from "./bindings/OrderItemInput";
import type { OrderPaymentPartInput } from "./bindings/OrderPaymentPartInput";
import type { PromotionItem } from "./bindings/PromotionItem";
import type { CreatePromotionInput } from "./bindings/CreatePromotionInput";
import type { EndPromotionInput } from "./bindings/EndPromotionInput";
import type { DashboardData } from "./bindings/DashboardData";
import type { Insight } from "./bindings/Insight";
import type { SeasonProfile } from "./bindings/SeasonProfile";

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
import type { SetCustomerPriceInput } from "./bindings/SetCustomerPriceInput";
import type { PrinterSettings } from "./bindings/PrinterSettings";
import type { PrinterResult } from "./bindings/PrinterResult";
import type { GenerateLabelsInput } from "./bindings/GenerateLabelsInput";
import type { GeneratedPdfResult } from "./bindings/GeneratedPdfResult";
import type { LabelLayout } from "./bindings/LabelLayout";
import type { LabelItem } from "./bindings/LabelItem";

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

export { AppError };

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
interface RawSaleForReturn {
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

export const api = {
  needsInitialSetup: () => call<boolean>("needs_initial_setup"),

  initialSetup: (input: SetupBusinessInput) =>
    call<AuthUser>("initial_setup", { input }),

  listLoginUsers: () => call<AuthUser[]>("list_login_users"),

  login: (username: string, pin: string) =>
    call<AuthUser>("login", { username, pin }),

  logout: () => call<void>("logout"),

  currentSession: () => call<AuthUser | null>("current_session"),

  reauthStepUp: (pin: string) => call<void>("reauth_step_up", { pin }),

  // Huella y rostro (R59-R61). El sensor lo valida el sistema operativo desde Rust.
  biometricStatus: (userId: string) => call<BiometricStatus>("biometric_status", { userId }),
  enableBiometric: (pin: string) => call<void>("enable_biometric", { pin }),
  disableBiometric: () => call<void>("disable_biometric"),
  loginBiometric: (userId: string) => call<AuthUser>("login_biometric", { userId }),
  reauthBiometric: () => call<void>("reauth_biometric"),

  bootstrap: () => call<Bootstrap>("bootstrap"),

  listProducts: (
    query = "",
    all = false,
    limit = 50,
    cursor?: string | null,
    filter: InventoryFilter = "",
  ) =>
    call<Product[]>("list_products", {
      query,
      all,
      limit,
      cursor: cursor ?? null,
      filter: filter || null,
    }),

  /** Totales de `queries::inventory_summary` sobre todo el catálogo activo. */
  inventorySummary: () =>
    call<{ count: number; value_cents: number; low: number; oversold: number }>("inventory_summary"),

  findProduct: (code: string) => call<Product | null>("find_product", { code }),

  matchesByCode: (code: string) =>
    call<Product[]>("matches_by_code", { code }),

  quoteCart: (input: {
    items: {
      productId?: string | null;
      code?: string | null;
      name?: string | null;
      qtyMilli: number;
      priceOverrideCents?: number | null;
      discount?: { percent?: number; amountCents?: number } | null;
      unit?: string | null;
    }[];
    cartDiscount?: { percent?: number; amountCents?: number } | null;
    customerId?: string | null;
  }) =>
    call<{
      lines: Array<{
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
      }>;
      grossCents: number;
      lineDiscountCents: number;
      cartDiscountCents: number;
      totalDiscountCents: number;
      subtotalCents: number;
      totalCents: number;
    }>("quote_cart", { input }),

  savePendingCart: (slot: number, name: string, cartJson: string) =>
    call<{ ok: boolean }>("save_pending_cart", { slot, name, cartJson }),

  getPendingCart: (slot: number) =>
    // Forma de `ops::cart::get_pending_cart`: el JSON ya viene leído en `cart`.
    call<{ cartIndex: number; name: string; cart: unknown; updatedAt: number } | null>("get_pending_cart", {
      slot,
    }),

  saveProduct: (input: ProductInput) =>
    call<{ id: string }>("save_product", { input }),

  addStock: (input: {
    productId: string;
    deltaMilli: number;
    reason: string;
    note: string;
  }) => call("add_stock", { input }),

  receiveStock: (input: {
    productId: string;
    qtyMilli: number;
    unitCostCents?: number | null;
    priceStrategy?: "KEEP" | "NEW_ONLY" | "ALL" | string;
    newPriceCents?: number | null;
    supplier?: string | null;
    reference?: string | null;
    note?: string | null;
    reason?: string | null;
  }) =>
    // Forma de `ops::stock::receive_stock`.
    call<{ product_id: string; stock_before_milli: number; stock_after_milli: number; qty_milli: number }>(
      "receive_stock",
      { input },
    ),

  listCodeConflicts: () =>
    call<Array<{ barcode: string; product_count: number }>>("list_code_conflicts"),

  resolveCodeConflict: (barcode: string, chosenProductId: string) =>
    call<{ ok: boolean }>("resolve_code_conflict", { barcode, chosenProductId }),

  listUnits: () =>
    call<Array<{ id: string; name: string; symbol: string; allowFractional: boolean }>>("list_units"),

  createSale: (input: SaleInput) => call<SaleResult>("create_sale", { input }),

  cancelSale: (id: string, reason: string) =>
    call("cancel_sale", { id, reason }),

  listSales: (
    from: number,
    to: number,
    limit = 50,
    cursor?: string | null,
  ) =>
    call<SaleSummary[]>("list_sales", {
      from,
      to,
      limit,
      cursor: cursor ?? null,
    }),

  getSale: (id: string) => call<SaleDetail | null>("get_sale", { id }),

  getSaleForReturn: async (id: string) =>
    toSaleForReturn(await call<RawSaleForReturn>("get_sale_for_return", { id })),

  registerRefund: (input: {
    saleId: string;
    items: Array<{
      saleItemId: string;
      qtyMilli: number;
      restock: boolean;
    }>;
    reason: string;
    reasonCode?: string;
    method?: string | null;
  }) =>
    // Forma de `ops::returns::register_refund`.
    call<{
      refundId: string;
      saleId: string;
      totalCents: number;
      creditCents: number;
      cashCents: number;
      method: string;
    }>("register_refund", { input }),

  listRefunds: (limit = 20) =>
    call<RefundRow[]>("list_refunds", { limit }),

  listCustomers: (query = "") =>
    call<Customer[]>("list_customers", { query }),

  listLoans: (customerId?: string) =>
    call<Loan[]>("list_loans", { customerId: customerId ?? null }),

  loanDetail: (id: string) => call<LoanDetail>("loan_detail", { id }),

  loanTotals: () => call<LoanTotals>("loan_totals"),

  grantLoan: (input: {
    customerId: string;
    amountCents: number;
    dueAt: number | null;
    note: string;
    fromCash: boolean;
  }) => call<{ id: string }>("grant_loan", { input }),

  addLoanPayment: (input: {
    loanId: string;
    amountCents: number;
    method: string;
    note: string;
    toCash: boolean;
  }) => call<{ id: string; balance_cents: number }>("add_loan_payment", { input }),

  saveCustomer: (input: CustomerInput) =>
    call<{ id: string }>("save_customer", { input }),

  addPayment: (input: {
    customerId: string;
    amountCents: number;
    method: string;
    note: string;
  }) => call("add_payment", { input }),

  cashStatus: () => call<CashStatus>("cash_status"),

  openCash: (input: { openingCents: number; note: string }) =>
    call("open_cash", { input }),

  closeCash: (input: { countedCents?: number | null; note: string }) =>
    call("close_cash", { input }),

  listCashCloses: (limit = 20) =>
    call<CashClose[]>("list_cash_closes", { limit }),

  combinedCashStatus: () => call<CombinedCashStatus>("combined_cash_status"),

  addCashMove: (input: {
    kind: "in" | "out";
    amountCents: number;
    reason: string;
  }) => call("add_cash_move", { input }),

  addExpense: (input: {
    category: string;
    amountCents: number;
    note: string;
  }) => call("add_expense", { input }),

  report: (from: number, to: number) =>
    call<Report>("report", { from, to }),

  syncStatus: () => call<SyncStatus>("sync_status"),

  startPairing: () =>
    call<{ svg: string; code: string; expires_in_ms: number }>(
      "start_pairing",
    ),

  pairWith: (code: string) =>
    call<{ device_id: string; name: string; address: string }>("pair_with", {
      input: { code },
    }),

  removePeer: (deviceId: string) =>
    call<{ removed: number }>("remove_peer", { deviceId }),

  revokeDevice: (deviceId: string, reason: string) =>
    call<unknown>("revoke_device", { deviceId, reason }),

  listQuarantine: () => call<QuarantineItem[]>("list_quarantine"),

  resolveQuarantine: (quarantineId: string, accept: boolean, note: string) =>
    call<unknown>("resolve_quarantine", { quarantineId, accept, note }),

  linkState: () => call<{ state: string; detail: string }>("current_link"),

  syncNow: (deviceId: string) => call<SyncResult>("sync_now", { deviceId }),

  triggerSyncAll: () => call<void>("trigger_sync_all"),

  dashboard: (period: "hoy" | "semana" | "mes" | "anio") => call<DashboardData>("dashboard", { period }),

  insights: (days: number) => call<Insight[]>("insights", { days }),

  seasons: () => call<SeasonProfile>("seasons"),

  seedDemoYear: () => call<{ sales: number; restocks: number; expenses: number }>("seed_demo_year"),

  importTablePreview: (input: ImportTableInput) => call<ImportTablePreview>("import_table_preview", { input }),

  importTableApply: (input: ImportTableInput) => call<ImportTableReport>("import_table_apply", { input }),

  exportBackup: () => call<{ path: string }>("export_backup"),

  driveStatus: () => call<DriveStatus>("drive_status"),

  driveConfigure: (input: DriveConfigInput) => call<void>("drive_configure", { input }),

  driveConnect: () => call<{ recoveryCode: string | null }>("drive_connect"),

  driveDisconnect: () => call<void>("drive_disconnect"),

  driveBackupNow: () => call<{ name: string }>("drive_backup_now"),


  importEleventa: (input: { fdbBase64?: string | null; fdbPath?: string | null }) =>
    call<{ ok: boolean; products: number }>("import_eleventa", { input }),

  seedDemo: () => call<{ created: number }>("seed_demo_data"),

  rebuild: () => call<{ hash: string }>("rebuild_projections"),

  debugState: () =>
    call<{
      hash: string;
      events: number;
      heads: { device_id: string; seq: number; hash: string }[];
    }>("debug_state"),

  renameDevice: (name: string) =>
    call<{ name: string }>("rename_device", { name }),

  printTicket: () => call<string>("print_ticket"),

  getPrinterSettings: () => call<PrinterSettings>("get_printer_settings"),

  savePrinterSettings: (settings: PrinterSettings) =>
    call<PrinterResult>("save_printer_settings", { settings }),

  testPrinter: (settings: PrinterSettings) =>
    call<PrinterResult>("test_printer", { settings }),

  printSaleTicket: (saleId: string) =>
    call<PrinterResult>("print_sale_ticket", { saleId }),

  openCashDrawer: () => call<PrinterResult>("open_cash_drawer"),

  listOrders: (status?: string | null, kind?: string | null) =>
    call<OrderDetail[]>("list_orders", {
      status: status ?? null,
      kind: kind ?? null,
    }),

  getOrder: (orderId: string) =>
    call<OrderDetail | null>("get_order", { orderId }),

  listOrdersDueToday: (startMs: number, endMs: number) =>
    call<OrderDetail[]>("list_orders_due_today", { startMs, endMs }),

  createOrder: (input: CreateOrderInput) =>
    call<OrderDetail>("create_order", { input }),

  addOrderDeposit: (input: AddDepositInput) =>
    call<void>("add_order_deposit", { input }),

  markOrderReady: (orderId: string, note?: string | null) =>
    call<void>("mark_order_ready", { orderId, note: note ?? null }),

  deliverOrder: (input: DeliverOrderInput) =>
    call<{
      orderId: string;
      saleId: string;
      folio: string;
      totalCents: number;
      paidCents: number;
    }>("deliver_order", { input }),

  cancelOrder: (input: CancelOrderInput) =>
    call<void>("cancel_order", { input }),

  listPromotions: () => call<PromotionItem[]>("list_promotions"),

  createPromotion: (input: CreatePromotionInput) =>
    call<{ id: string }>("create_promotion", { input }),

  endPromotion: (input: EndPromotionInput) =>
    call<{ id: string }>("end_promotion", { input }),

  setCustomerSpecialPrice: (input: SetCustomerPriceInput) =>
    call<{ success: boolean }>("set_customer_special_price", { input }),

  checkCompatibility: () =>
    call<{
      timestamp: number;
      osName: string;
      osVersion: string;
      ramMb: number | null;
      diskFreeMb: number | null;
      portAvailable: boolean;
      hasGpuAcceleration: boolean;
      checks: {
        id: string;
        label: string;
        value: string;
        status: "ok" | "aviso" | "bloquea";
        message: string;
        action?: string | null;
      }[];
      overallStatus: "ok" | "aviso" | "bloquea";
      recommendLightMode: boolean;
    }>("check_compatibility"),

  assignInternalEan13: (productId: string) =>
    call<string>("assign_internal_ean13", { productId }),

  getAvailableLabelLayouts: () =>
    call<LabelLayout[]>("get_available_label_layouts"),

  generateLabelsPdf: (input: GenerateLabelsInput) =>
    call<GeneratedPdfResult>("generate_labels_pdf", { input }),

  generateCodeSheetPdf: () =>
    call<GeneratedPdfResult>("generate_code_sheet_pdf"),
};
