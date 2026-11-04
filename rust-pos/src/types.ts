export type Barcode = { barcode: string; label: string };

export type Product = {
  id: string;
  barcode: string;
  internal_code: string | null;
  name: string;
  category: string;
  price_cents: number;
  cost_cents: number | null;
  unit: string;
  stock_min_milli: number;
  stock_milli: number;
  active: boolean;
  barcodes: Barcode[];
};

export type Customer = {
  id: string;
  name: string;
  phone: string;
  note: string;
  balance_cents: number;
  last_sale: number | null;
};

export type SaleItem = {
  id: string;
  product_id: string | null;
  code: string;
  name: string;
  qty_milli: number;
  unit_price_cents: number;
  unit_cost_cents: number | null;
  discount_cents: number;
  subtotal_cents: number;
};

export type SaleSummary = {
  id: string;
  folio: string;
  device_id: string;
  created_at: number;
  subtotal_cents: number;
  discount_cents: number;
  total_cents: number;
  paid_cents: number;
  change_cents: number;
  payment_method: string;
  customer_id: string | null;
  status: "cerrada" | "cancelada";
  note: string;
  cancel_reason: string;
  items: number;
  summary: string | null;
};

export type SaleDetail = Omit<SaleSummary, "items" | "summary"> & {
  items: SaleItem[];
};

export type CashMove = {
  id: string;
  kind: "in" | "out";
  amount_cents: number;
  reason: string;
  created_at: number;
};

export type CashStatus =
  | {
      open: false;
      last: null | {
        id: string;
        opened_at: number;
        closed_at: number | null;
        opening_cents: number;
        counted_cents: number | null;
        expected_cents: number | null;
        difference_cents: number | null;
      };
    }
  | {
      open: true;
      session: { id: string; opened_at: number; opening_cents: number };
      cash_sales_cents: number;
      moves_in_cents: number;
      moves_out_cents: number;
      expected_cents: number;
      sales_count: number;
      moves: CashMove[];
    };

export type Peer = {
  device_id: string;
  name: string;
  address: string;
  last_seen: number | null;
  last_result: string;
};

export type Device = {
  id: string;
  name: string;
  short_code: string;
  events: number;
  data_dir: string;
};

export type SyncInfo = {
  port: number;
  ip: string;
  peers: Peer[];
};

export type Bootstrap = {
  products: Product[];
  customers: Customer[];
  cash: CashStatus;
  recent_sales: SaleSummary[];
  device: Device;
  sync: SyncInfo;
};

export type SyncStatus = {
  device: Device;
  port: number;
  ip: string;
  token: string;
  peers: Peer[];
  heads: { device_id: string; seq: number; hash: string }[];
  conflicts?: number;
};

export type Report = {
  tickets: number;
  total_cents: number;
  discount_cents: number;
  paid_cents: number;
  profit_cents: number;
  expenses_cents: number;
  net_cents: number;
  average_ticket_cents: number;
  top_products: {
    product_id: string | null;
    name: string;
    qty_milli: number;
    total_cents: number;
  }[];
  by_method: { method: string; count: number; total_cents: number }[];
  by_day: { day: string; count: number; total_cents: number }[];
};

export type CartLine = {
  key: string;
  product: Product;
  qty_milli: number;
  discount_cents: number;
};

export type SaleResult = {
  id: string;
  folio: string;
  total_cents: number;
  paid_cents: number;
  change_cents: number;
};

export type SyncResult = {
  peer: string;
  name: string;
  received: number;
  sent: number;
  summary: string;
};

export type LoanStatus = "vigente" | "vencido" | "liquidado";

export type Loan = {
  id: string;
  customer_id: string;
  customer_name: string;
  amount_cents: number;
  paid_cents: number;
  balance_cents: number;
  progress_pct: number;
  due_at: number | null;
  note: string;
  created_at: number;
  from_cash: boolean;
  status: LoanStatus;
};

export type LoanDetail = Loan & {
  payments: {
    id: string;
    amount_cents: number;
    method: string;
    note: string;
    created_at: number;
  }[];
};

export type LoanTotals = {
  outstanding_cents: number;
  active: number;
  overdue: number;
};
