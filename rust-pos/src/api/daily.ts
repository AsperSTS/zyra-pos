import { call } from "./client";
import { BiometricStatus, CustomerInput, InventoryFilter, ProductInput, RawSaleForReturn, RefundRow, SaleInput, toSaleForReturn } from "./types";
import type { AuthUser, Bootstrap, Customer, Loan, LoanDetail, LoanTotals, Product, SaleDetail, SaleResult, SaleSummary, SetupBusinessInput } from "../bindings";

/** Sesión, catálogo, carrito, ventas, devoluciones y clientes: lo que se usa todo el día. */
export const dailyApi = {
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
};
