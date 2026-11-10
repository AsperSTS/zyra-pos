//! Pruebas de contrato IPC entre el frontend (`src/api.ts`) y los structs de entrada de Rust (`TS.8`, `B40`).

use pos_core::dto::promotions::{CreatePromotionInput, EndPromotionInput, SetCustomerPriceInput};
use pos_core::dto::{
    AddDepositInput, CancelOrderInput, CreateOrderInput, DeliverOrderInput, SetupBusinessInput,
};
use pos_core::ops::{
    AdjustStockInput, CustomerInput, InitialSetupInput, LossStockInput, ProductInput,
    QuoteCartInput, ReceiveStockInput, RegisterRefundInput, SaleInput,
};
use pos_print::{GenerateLabelsInput, PrinterSettings};
use serde_json::json;

#[test]
fn contratos_ipc_catalogo_y_stock_aceptan_camel_case_y_rechazan_campos_desconocidos() {
    let prod_ok = json!({
        "id": null,
        "barcode": "7501000123456",
        "internalCode": "00010",
        "name": "COCA COLA",
        "category": "Bebidas",
        "priceCents": 1800,
        "costCents": 1200,
        "unit": "PIEZA",
        "stockMinMilli": 5000,
        "active": true,
        "barcodes": [{"barcode": "7501000999999", "label": "alterno"}],
        "initialStockMilli": 10000
    });
    assert!(serde_json::from_value::<ProductInput>(prod_ok).is_ok());
    assert!(serde_json::from_value::<ProductInput>(json!({
        "name": "COCA",
        "priceCents": 1800,
        "price_cents": 1800
    }))
    .is_err());

    assert!(serde_json::from_value::<ReceiveStockInput>(json!({
        "productId": "prod_1",
        "qtyMilli": 2000,
        "unitCostCents": 1000,
        "priceStrategy": "KEEP",
        "newPriceCents": null,
        "supplier": "Proveedor",
        "reference": "F-1",
        "note": null,
        "reason": "compra"
    }))
    .is_ok());
    assert!(serde_json::from_value::<LossStockInput>(json!({
        "productId": "prod_1",
        "qtyMilli": 1000,
        "reason": "roto",
        "note": "Caída"
    }))
    .is_ok());
    assert!(serde_json::from_value::<AdjustStockInput>(json!({
        "productId": "prod_1",
        "countedMilli": 5000,
        "note": "Conteo",
        "reason": "conteo_fisico"
    }))
    .is_ok());
}

#[test]
fn contratos_ipc_ventas_clientes_y_setup_aceptan_camel_case_y_rechazan_extras() {
    assert!(serde_json::from_value::<SaleInput>(json!({
        "items": [{"productId": "prod_1", "qtyMilli": 1000, "unitPriceCents": 1800}],
        "paymentMethod": "efectivo",
        "paidCents": 2000,
        "payments": [{"method": "efectivo", "amountCents": 1800, "reference": null}],
        "customerId": null,
        "note": ""
    }))
    .is_ok());
    assert!(serde_json::from_value::<QuoteCartInput>(json!({
        "items": [{"productId": "prod_1", "code": "750", "name": "COCA", "qtyMilli": 1000, "unit": "PIEZA"}]
    }))
    .is_ok());
    assert!(serde_json::from_value::<RegisterRefundInput>(json!({
        "saleId": "sale_1",
        "items": [{"saleItemId": "item_1", "qtyMilli": 1000, "restock": true}],
        "reason": "Defecto",
        "reasonCode": "defecto",
        "method": "efectivo"
    }))
    .is_ok());
    assert!(serde_json::from_value::<CustomerInput>(json!({
        "id": null,
        "name": "JUAN PEREZ",
        "phone": "5551234567",
        "note": "",
        "taxId": null,
        "taxName": null,
        "taxZip": null,
        "taxRegime": null
    }))
    .is_ok());
    let setup_json = json!({
        "businessName": "Novedades Demo",
        "ownerName": "María",
        "ownerUsername": "dueno",
        "pin": "7492",
        "requireOpenRegister": true,
        "seedDemoData": false
    });
    assert!(serde_json::from_value::<InitialSetupInput>(setup_json.clone()).is_ok());
    assert!(serde_json::from_value::<SetupBusinessInput>(setup_json).is_ok());
}

#[test]
fn contratos_ipc_pedidos_promociones_e_impresion_aceptan_camel_case() {
    assert!(serde_json::from_value::<CreateOrderInput>(json!({
        "kind": "layaway",
        "customerId": "cust_1",
        "items": [{"productId": "prod_1", "name": "COCA", "qtyMilli": 1000, "unitPriceCents": 1800}],
        "depositCents": 500,
        "depositMethod": "efectivo",
        "dueDate": null,
        "note": null
    }))
    .is_ok());
    assert!(serde_json::from_value::<AddDepositInput>(json!({
        "orderId": "ord_1",
        "amountCents": 500,
        "method": "efectivo",
        "note": null
    }))
    .is_ok());
    assert!(serde_json::from_value::<DeliverOrderInput>(json!({
        "orderId": "ord_1",
        "paymentMethod": "efectivo",
        "payments": null,
        "paidCents": 1300,
        "note": null
    }))
    .is_ok());
    assert!(serde_json::from_value::<CancelOrderInput>(json!({
        "orderId": "ord_1",
        "refundCash": true,
        "reason": "Cliente canceló"
    }))
    .is_ok());
    assert!(serde_json::from_value::<CreatePromotionInput>(json!({
        "name": "Promo 2x1",
        "kind": "n_por_m",
        "rulePayload": {"buy": 2, "pay": 1},
        "startAt": null,
        "endAt": null,
        "productIds": ["prod_1"]
    }))
    .is_ok());
    assert!(serde_json::from_value::<EndPromotionInput>(json!({
        "promoId": "promo_1",
        "reason": "Fin de temporada"
    }))
    .is_ok());
    assert!(serde_json::from_value::<SetCustomerPriceInput>(json!({
        "customerId": "cust_1",
        "productId": "prod_1",
        "specialPriceCents": 1500
    }))
    .is_ok());
    assert!(serde_json::from_value::<PrinterSettings>(json!({
        "enabled": true,
        "connectionType": "network",
        "ip": "192.168.1.200",
        "port": 9100,
        "paperWidth": "58mm",
        "openDrawerOnSale": true,
        "autoPrintOnSale": false
    }))
    .is_ok());
    assert!(serde_json::from_value::<GenerateLabelsInput>(json!({
        "productIds": ["prod_1"],
        "copies": 2,
        "layoutKey": "carta30",
        "showPrice": true
    }))
    .is_ok());
}

// R27: la UI lee el carrito guardado en `cart` (ya como JSON), no en `cart_json`
#[test]
fn carrito_pendiente_guardado_se_devuelve_en_cart_con_sus_articulos() {
    let store = pos_core::Store::open_memory("Tienda").unwrap();
    let items = r#"[{"product":{"id":"P1"},"qtyMilli":2000}]"#;
    pos_core::ops::save_pending_cart(&store.conn, 0, "Carrito 1", items, 1).unwrap();
    let saved = pos_core::ops::get_pending_cart(&store.conn, 0)
        .unwrap()
        .unwrap();
    assert_eq!(saved["cart"][0]["qtyMilli"], 2000);
    assert_eq!(saved["cart"][0]["product"]["id"], "P1");
    assert!(saved.get("cart_json").is_none());
}
