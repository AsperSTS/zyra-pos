import { call } from "./client";
import { CashClose, CombinedCashStatus, DriveConfigInput, DriveStatus, ImportTableInput, ImportTablePreview, ImportTableReport, QuarantineItem } from "./types";
import type { CashStatus, Report, SyncResult, SyncStatus } from "../bindings";
import type { DashboardData } from "../bindings/DashboardData";
import type { Insight } from "../bindings/Insight";
import type { SeasonProfile } from "../bindings/SeasonProfile";
import type { FinanceAnalysis } from "../bindings/FinanceAnalysis";
import type { ForecastAnalysis } from "../bindings/ForecastAnalysis";
import type { ProductsAnalysis } from "../bindings/ProductsAnalysis";
import type { SalesAnalysis } from "../bindings/SalesAnalysis";
import type { StockAnalysis } from "../bindings/StockAnalysis";

/** Caja, reportes, equipos, sincronización, respaldos y diagnóstico de la tienda. */
export const shopApi = {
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

  /** `at` ancla el periodo a una fecha pasada (fin de un mes o de un año); sin él, ahora. */
  dashboard: (period: "hoy" | "semana" | "mes" | "anio", at?: number | null) =>
    call<DashboardData>("dashboard", { period, at: at ?? null }),

  salesMonths: () => call<{ month: string; tickets: number }[]>("sales_months"),

  insights: (days: number) => call<Insight[]>("insights", { days }),

  seasons: () => call<SeasonProfile>("seasons"),

  /** Análisis del negocio sobre el rango `[from, to)` (milisegundos). */
  analysisSales: (from: number, to: number) => call<SalesAnalysis>("analysis_sales", { from, to }),
  analysisFinance: (from: number, to: number) => call<FinanceAnalysis>("analysis_finance", { from, to }),
  analysisProducts: (from: number, to: number) => call<ProductsAnalysis>("analysis_products", { from, to }),
  analysisStock: () => call<StockAnalysis>("analysis_stock"),
  analysisForecast: () => call<ForecastAnalysis>("analysis_forecast"),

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
};
