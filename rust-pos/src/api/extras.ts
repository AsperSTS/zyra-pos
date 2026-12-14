import { call } from "./client";
import type { OrderDetail } from "../bindings/OrderDetail";
import type { CreateOrderInput } from "../bindings/CreateOrderInput";
import type { AddDepositInput } from "../bindings/AddDepositInput";
import type { DeliverOrderInput } from "../bindings/DeliverOrderInput";
import type { CancelOrderInput } from "../bindings/CancelOrderInput";
import type { PromotionItem } from "../bindings/PromotionItem";
import type { CreatePromotionInput } from "../bindings/CreatePromotionInput";
import type { EndPromotionInput } from "../bindings/EndPromotionInput";
import type { SetCustomerPriceInput } from "../bindings/SetCustomerPriceInput";
import type { PrinterSettings } from "../bindings/PrinterSettings";
import type { PrinterResult } from "../bindings/PrinterResult";
import type { GenerateLabelsInput } from "../bindings/GenerateLabelsInput";
import type { GeneratedPdfResult } from "../bindings/GeneratedPdfResult";
import type { LabelLayout } from "../bindings/LabelLayout";

/** Impresión, pedidos, promociones, compatibilidad y etiquetas. */
export const extrasApi = {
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

  deletePromotion: (promoId: string) =>
    call<{ id: string }>("delete_promotion", { promoId }),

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

  generateCodeSheetPdf: (productIds?: string[]) =>
    call<GeneratedPdfResult>(
      "generate_code_sheet_pdf",
      productIds && productIds.length > 0 ? { productIds } : {},
    ),

  saveAndRevealPdf: (filename: string, base64: string) =>
    call<string>("save_and_reveal_pdf", { filename, base64 }),
};
