import { invoke } from "@tauri-apps/api/core";
import type {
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
  SyncResult,
  SyncStatus,
} from "./bindings";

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
  customerId?: string | null;
  discountCents?: number;
  note?: string;
};

export type CustomerInput = {
  id?: string | null;
  name: string;
  phone?: string;
  note?: string;
};

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),

  listProducts: (query = "", all = false) =>
    invoke<Product[]>("list_products", { query, all }),

  findProduct: (code: string) => invoke<Product | null>("find_product", { code }),

  saveProduct: (input: ProductInput) =>
    invoke<{ id: string }>("save_product", { input }),

  addStock: (input: {
    productId: string;
    deltaMilli: number;
    reason: string;
    note: string;
  }) => invoke("add_stock", { input }),

  createSale: (input: SaleInput) => invoke<SaleResult>("create_sale", { input }),

  cancelSale: (id: string, reason: string) =>
    invoke("cancel_sale", { id, reason }),

  listSales: (from: number, to: number, limit = 100) =>
    invoke<SaleSummary[]>("list_sales", { from, to, limit }),

  getSale: (id: string) => invoke<SaleDetail | null>("get_sale", { id }),

  listCustomers: (query = "") =>
    invoke<Customer[]>("list_customers", { query }),

  listLoans: (customerId?: string) =>
    invoke<Loan[]>("list_loans", { customerId: customerId ?? null }),

  loanDetail: (id: string) => invoke<LoanDetail>("loan_detail", { id }),

  loanTotals: () => invoke<LoanTotals>("loan_totals"),

  grantLoan: (input: {
    customerId: string;
    amountCents: number;
    dueAt: number | null;
    note: string;
    fromCash: boolean;
  }) => invoke<{ id: string }>("grant_loan", { input }),

  addLoanPayment: (input: {
    loanId: string;
    amountCents: number;
    method: string;
    note: string;
    toCash: boolean;
  }) => invoke<{ id: string; balance_cents: number }>("add_loan_payment", { input }),

  saveCustomer: (input: CustomerInput) =>
    invoke<{ id: string }>("save_customer", { input }),

  addPayment: (input: {
    customerId: string;
    amountCents: number;
    method: string;
    note: string;
  }) => invoke("add_payment", { input }),

  cashStatus: () => invoke<CashStatus>("cash_status"),

  openCash: (input: { openingCents: number; note: string }) =>
    invoke("open_cash", { input }),

  closeCash: (input: { countedCents: number; note: string }) =>
    invoke("close_cash", { input }),

  addCashMove: (input: {
    kind: "in" | "out";
    amountCents: number;
    reason: string;
  }) => invoke("add_cash_move", { input }),

  addExpense: (input: {
    category: string;
    amountCents: number;
    note: string;
  }) => invoke("add_expense", { input }),

  report: (from: number, to: number) =>
    invoke<Report>("report", { from, to }),

  syncStatus: () => invoke<SyncStatus>("sync_status"),

  startPairing: () =>
    invoke<{ svg: string; code: string; expires_in_ms: number }>(
      "start_pairing",
    ),

  pairWith: (code: string) =>
    invoke<{ device_id: string; name: string; address: string }>("pair_with", {
      input: { code },
    }),

  removePeer: (deviceId: string) =>
    invoke<{ removed: number }>("remove_peer", { deviceId }),

  linkState: () => invoke<{ state: string; detail: string }>("current_link"),

  syncNow: (deviceId: string) => invoke<SyncResult>("sync_now", { deviceId }),

  exportBackup: () => invoke<{ path: string }>("export_backup"),

  seedDemo: () => invoke<{ created: number }>("seed_demo_data"),

  rebuild: () => invoke<{ hash: string }>("rebuild_projections"),

  debugState: () =>
    invoke<{
      hash: string;
      events: number;
      heads: { device_id: string; seq: number; hash: string }[];
    }>("debug_state"),

  renameDevice: (name: string) =>
    invoke<{ name: string }>("rename_device", { name }),

  printTicket: () => invoke<string>("print_ticket"),
};
