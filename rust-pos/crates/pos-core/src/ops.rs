//! Operaciones de negocio. Cada una termina en uno o más eventos.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::normalize;
use crate::now_ms;
use crate::store::Store;

pub const PAYMENT_CASH: &str = "efectivo";
pub const PAYMENT_CARD: &str = "tarjeta";
pub const PAYMENT_TRANSFER: &str = "transferencia";
pub const PAYMENT_CREDIT: &str = "fiado";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarcodeInput {
    pub barcode: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductInput {
    pub id: Option<String>,
    pub barcode: Option<String>,
    pub internal_code: Option<String>,
    pub name: String,
    pub category: Option<String>,
    pub price_cents: i64,
    pub cost_cents: Option<i64>,
    pub unit: Option<String>,
    pub stock_min_milli: Option<i64>,
    pub active: Option<bool>,
    pub barcodes: Option<Vec<BarcodeInput>>,
    pub initial_stock_milli: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemInput {
    pub product_id: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub qty_milli: i64,
    pub unit_price_cents: i64,
    pub discount_cents: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleInput {
    pub items: Vec<SaleItemInput>,
    pub payment_method: String,
    #[serde(default)]
    pub paid_cents: i64,
    pub customer_id: Option<String>,
    #[serde(default)]
    pub discount_cents: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomerInput {
    pub id: Option<String>,
    pub name: String,
    pub phone: Option<String>,
    pub note: Option<String>,
}

pub fn upsert_product(store: &mut Store, input: ProductInput) -> Result<Value> {
    if input.name.trim().is_empty() {
        return Err(Error::msg("El producto necesita un nombre."));
    }
    if input.price_cents < 0 {
        return Err(Error::msg("El precio no puede ser negativo."));
    }

    let existing = input.id.as_deref().and_then(|id| {
        store
            .conn
            .query_row(
                "SELECT internal_code FROM products WHERE id = ?1",
                params![id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
    });

    let id = input.id.unwrap_or_else(|| Uuid::now_v7().to_string());
    let internal_code = input
        .internal_code
        .filter(|c| !c.trim().is_empty())
        .or(existing)
        .or_else(|| next_internal_code(&store.conn).ok());

    let barcode = input
        .barcode
        .filter(|b| !b.trim().is_empty())
        .or_else(|| internal_code.clone())
        .unwrap_or_default();

    let barcodes: Vec<Value> = input
        .barcodes
        .unwrap_or_default()
        .into_iter()
        .filter(|b| !b.barcode.trim().is_empty())
        .map(|b| json!({"barcode": b.barcode.trim(), "label": b.label}))
        .collect();

    let initial = input.initial_stock_milli.unwrap_or(0);
    let product = json!({
        "id": id,
        "barcode": barcode,
        "internal_code": internal_code,
        "name": input.name.trim(),
        "search_name": normalize(input.name.trim()),
        "category": input.category.unwrap_or_default(),
        "price_cents": input.price_cents,
        "cost_cents": input.cost_cents,
        "unit": input.unit.unwrap_or_else(|| "PIEZA".to_string()),
        "stock_min_milli": input.stock_min_milli.unwrap_or(5000),
        "active": input.active.unwrap_or(true),
    });

    store.emit(
        "product.upsert",
        json!({"product": product, "barcodes": barcodes}),
    )?;

    if initial > 0 {
        store.emit(
            "stock.received",
            json!({
                "product_id": id,
                "delta_milli": initial,
                "reason": "inicial",
                "note": "Stock inicial",
            }),
        )?;
    }

    Ok(json!({"id": id}))
}

pub fn add_stock(
    store: &mut Store,
    product_id: &str,
    delta_milli: i64,
    reason: &str,
    note: &str,
) -> Result<Value> {
    if delta_milli == 0 {
        return Err(Error::msg("La cantidad debe ser distinta de cero."));
    }
    let exists: i64 = store.conn.query_row(
        "SELECT COUNT(*) FROM products WHERE id = ?1",
        params![product_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(Error::msg("El producto no existe."));
    }
    store.emit(
        "stock.received",
        json!({
            "product_id": product_id,
            "delta_milli": delta_milli,
            "reason": reason,
            "note": note,
        }),
    )?;
    Ok(json!({"ok": true}))
}

pub fn create_sale(store: &mut Store, input: SaleInput) -> Result<Value> {
    if input.items.is_empty() {
        return Err(Error::msg("El carrito está vacío."));
    }
    match input.payment_method.as_str() {
        PAYMENT_CASH | PAYMENT_CARD | PAYMENT_TRANSFER | PAYMENT_CREDIT => {}
        other => return Err(Error::msg(format!("Forma de pago desconocida: {other}"))),
    }

    let mut prepared = Vec::new();
    let mut gross_sum: i64 = 0;
    let mut line_discount_sum: i64 = 0;

    for item in &input.items {
        if item.qty_milli <= 0 {
            return Err(Error::msg("La cantidad debe ser mayor que cero."));
        }
        if item.unit_price_cents < 0 {
            return Err(Error::msg("El precio no puede ser negativo."));
        }

        let (name, code, cost) = match item.product_id.as_deref() {
            Some(product_id) => {
                let found = store
                    .conn
                    .query_row(
                        "SELECT name, barcode, cost_cents FROM products WHERE id = ?1",
                        params![product_id],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, String>(1)?,
                                row.get::<_, Option<i64>>(2)?,
                            ))
                        },
                    )
                    .optional()?;
                match found {
                    Some((name, code, cost)) => (name, code, cost),
                    None => return Err(Error::msg("Uno de los productos ya no existe.")),
                }
            }
            None => (
                item.name.clone().unwrap_or_else(|| "Producto".to_string()),
                item.code.clone().unwrap_or_default(),
                None,
            ),
        };

        let gross = (item.qty_milli * item.unit_price_cents + 500) / 1000;
        let line_discount = item.discount_cents.unwrap_or(0).clamp(0, gross);
        gross_sum += gross;
        line_discount_sum += line_discount;
        prepared.push((item, name, code, cost, gross, line_discount));
    }

    let cart_discount = input
        .discount_cents
        .clamp(0, (gross_sum - line_discount_sum).max(0));
    let weights: Vec<i64> = prepared.iter().map(|p| p.4).collect();
    let allocated = allocate(cart_discount, &weights);

    let mut total = 0i64;
    let mut items_payload = Vec::new();
    for (index, (item, name, code, cost, gross, line_discount)) in prepared.into_iter().enumerate()
    {
        let extra = allocated.get(index).copied().unwrap_or(0);
        let subtotal = (gross - line_discount - extra).max(0);
        total += subtotal;
        items_payload.push(json!({
            "id": Uuid::now_v7().to_string(),
            "product_id": item.product_id,
            "code": code,
            "name": name,
            "qty_milli": item.qty_milli,
            "unit_price_cents": item.unit_price_cents,
            "unit_cost_cents": cost,
            "discount_cents": line_discount + extra,
            "subtotal_cents": subtotal,
        }));
    }

    let (paid, change) = match input.payment_method.as_str() {
        PAYMENT_CREDIT => {
            if input.customer_id.as_deref().unwrap_or("").is_empty() {
                return Err(Error::msg("Un fiado necesita cliente."));
            }
            (0, 0)
        }
        PAYMENT_CASH => {
            if input.paid_cents < total {
                return Err(Error::msg("El efectivo recibido no alcanza."));
            }
            (input.paid_cents, input.paid_cents - total)
        }
        _ => (total, 0),
    };

    let now = now_ms();
    let sale_id = Uuid::now_v7().to_string();
    let folio = format!("{}-{:04}", store.short_code, store.peek_next_seq());
    let sale = json!({
        "id": sale_id,
        "folio": folio,
        "device_id": store.device_id,
        "created_at": now,
        "subtotal_cents": gross_sum - line_discount_sum,
        "discount_cents": cart_discount,
        "total_cents": total,
        "paid_cents": paid,
        "change_cents": change,
        "payment_method": input.payment_method,
        "customer_id": input.customer_id,
        "note": input.note,
        "status": "cerrada",
    });

    store.emit(
        "sale.completed",
        json!({"sale": sale, "items": items_payload}),
    )?;

    Ok(json!({
        "id": sale_id,
        "folio": folio,
        "total_cents": total,
        "paid_cents": paid,
        "change_cents": change,
    }))
}

pub fn cancel_sale(store: &mut Store, sale_id: &str, reason: &str) -> Result<Value> {
    let status = store
        .conn
        .query_row(
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM sale_cancellations WHERE sale_id = ?1) THEN 'cancelada' ELSE status END FROM sales WHERE id = ?1",
            params![sale_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    match status.as_deref() {
        None => return Err(Error::msg("La venta no existe.")),
        Some("cancelada") => return Err(Error::msg("La venta ya está cancelada.")),
        _ => {}
    }
    store.emit(
        "sale.cancelled",
        json!({"sale_id": sale_id, "reason": reason}),
    )?;
    Ok(json!({"ok": true}))
}

pub fn upsert_customer(store: &mut Store, input: CustomerInput) -> Result<Value> {
    if input.name.trim().is_empty() {
        return Err(Error::msg("El cliente necesita un nombre."));
    }
    let id = input.id.unwrap_or_else(|| Uuid::now_v7().to_string());
    let customer = json!({
        "id": id,
        "name": input.name.trim(),
        "phone": input.phone.unwrap_or_default(),
        "note": input.note.unwrap_or_default(),
    });
    store.emit("customer.upsert", json!({"customer": customer}))?;
    Ok(json!({"id": id}))
}

pub fn add_payment(
    store: &mut Store,
    customer_id: &str,
    amount_cents: i64,
    method: &str,
    note: &str,
) -> Result<Value> {
    if amount_cents <= 0 {
        return Err(Error::msg("El abono debe ser mayor que cero."));
    }
    let exists: i64 = store.conn.query_row(
        "SELECT COUNT(*) FROM customers WHERE id = ?1",
        params![customer_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(Error::msg("El cliente no existe."));
    }
    let payment_id = Uuid::now_v7().to_string();
    store.emit(
        "payment.received",
        json!({
            "id": payment_id,
            "customer_id": customer_id,
            "sale_id": null,
            "amount_cents": amount_cents,
            "method": method,
            "note": note,
            "created_at": now_ms(),
            "device_id": store.device_id,
        }),
    )?;
    Ok(json!({"id": payment_id}))
}

pub fn open_cash(store: &mut Store, opening_cents: i64, note: &str) -> Result<Value> {
    if opening_cents < 0 {
        return Err(Error::msg("El fondo no puede ser negativo."));
    }
    if let Some(open) = open_session(store)? {
        return Err(Error::msg(format!(
            "Ya hay una caja abierta desde {}.",
            open.1
        )));
    }
    let session_id = Uuid::now_v7().to_string();
    let opened_at = now_ms();
    store.emit(
        "cash.opened",
        json!({
            "session": {
                "id": session_id,
                "device_id": store.device_id,
                "opened_at": opened_at,
                "opening_cents": opening_cents,
                "note": note,
            }
        }),
    )?;
    Ok(json!({"id": session_id}))
}

pub fn close_cash(store: &mut Store, counted_cents: i64, note: &str) -> Result<Value> {
    if counted_cents < 0 {
        return Err(Error::msg("El conteo no puede ser negativo."));
    }
    let Some((session_id, opened_at, opening_cents)) = open_session(store)? else {
        return Err(Error::msg("No hay caja abierta."));
    };

    let cash_sales: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(total_cents), 0) FROM sales
         WHERE device_id = ?1 AND payment_method = 'efectivo'
           AND status = 'cerrada'
           AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = sales.id)
           AND created_at >= ?2",
        params![store.device_id, opened_at],
        |row| row.get(0),
    )?;
    let moves: i64 = store.conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN kind = 'in' THEN amount_cents ELSE -amount_cents END), 0)
         FROM cash_moves WHERE session_id = ?1",
        params![session_id],
        |row| row.get(0),
    )?;
    let expected = opening_cents + cash_sales + moves;
    let difference = counted_cents - expected;
    let closed_at = now_ms();

    store.emit(
        "cash.closed",
        json!({
            "session_id": session_id,
            "closed_at": closed_at,
            "counted_cents": counted_cents,
            "expected_cents": expected,
            "difference_cents": difference,
            "note": note,
        }),
    )?;

    Ok(json!({
        "session_id": session_id,
        "expected_cents": expected,
        "counted_cents": counted_cents,
        "difference_cents": difference,
    }))
}

pub fn add_cash_move(
    store: &mut Store,
    kind: &str,
    amount_cents: i64,
    reason: &str,
) -> Result<Value> {
    if amount_cents <= 0 {
        return Err(Error::msg("El monto debe ser mayor que cero."));
    }
    if kind != "in" && kind != "out" {
        return Err(Error::msg("El movimiento debe ser 'in' o 'out'."));
    }
    let Some((session_id, _, _)) = open_session(store)? else {
        return Err(Error::msg("No hay caja abierta."));
    };
    let move_id = Uuid::now_v7().to_string();
    store.emit(
        "cash.moved",
        json!({
            "id": move_id,
            "session_id": session_id,
            "kind": kind,
            "amount_cents": amount_cents,
            "reason": reason,
            "created_at": now_ms(),
            "device_id": store.device_id,
        }),
    )?;
    Ok(json!({"id": move_id}))
}

pub fn add_expense(
    store: &mut Store,
    category: &str,
    amount_cents: i64,
    note: &str,
) -> Result<Value> {
    if amount_cents <= 0 {
        return Err(Error::msg("El gasto debe ser mayor que cero."));
    }
    let id = Uuid::now_v7().to_string();
    store.emit(
        "expense.recorded",
        json!({
            "id": id,
            "category": category,
            "amount_cents": amount_cents,
            "note": note,
            "created_at": now_ms(),
            "device_id": store.device_id,
        }),
    )?;
    Ok(json!({"id": id}))
}

fn open_session(store: &Store) -> Result<Option<(String, i64, i64)>> {
    let open = store
        .conn
        .query_row(
            "SELECT cs.id, cs.opened_at, cs.opening_cents FROM cash_sessions cs
             WHERE cs.device_id = ?1
               AND NOT EXISTS (SELECT 1 FROM cash_closes cc WHERE cc.session_id = cs.id)
             ORDER BY cs.opened_at DESC LIMIT 1",
            params![store.device_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(open)
}

fn next_internal_code(conn: &Connection) -> Result<String> {
    for n in 1..10_000 {
        let code = format!("{n:04}");
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM products WHERE internal_code = ?1",
            params![code],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Ok(code);
        }
    }
    Err(Error::msg("No hay códigos internos libres."))
}

/// Reparte un descuento de carrito proporcionalmente al importe de cada línea.
fn allocate(total: i64, weights: &[i64]) -> Vec<i64> {
    if total <= 0 || weights.is_empty() {
        return vec![0; weights.len()];
    }
    let sum: i64 = weights.iter().sum();
    if sum <= 0 {
        return vec![0; weights.len()];
    }
    let mut out = Vec::with_capacity(weights.len());
    let mut used = 0;
    for (index, weight) in weights.iter().enumerate() {
        if index + 1 == weights.len() {
            out.push((total - used).max(0));
        } else {
            let part = total * weight / sum;
            used += part;
            out.push(part);
        }
    }
    out
}

/// Entrega un préstamo de dinero a un cliente. Con `from_cash`, sale de la caja
/// abierta de este equipo y queda registrado como salida de caja.
pub fn grant_loan(
    store: &mut Store,
    customer_id: &str,
    amount_cents: i64,
    due_at: Option<i64>,
    note: &str,
    from_cash: bool,
) -> Result<Value> {
    if amount_cents <= 0 {
        return Err(Error::msg("El préstamo debe ser mayor que cero."));
    }
    let customer_name: String = store
        .conn
        .query_row(
            "SELECT name FROM customers WHERE id = ?1",
            params![customer_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::msg("El cliente no existe."))?;
    let session = if from_cash {
        Some(
            open_session(store)?
                .ok_or_else(|| Error::msg("No hay caja abierta."))?
                .0,
        )
    } else {
        None
    };
    let loan_id = Uuid::now_v7().to_string();
    let now = now_ms();
    store.emit(
        "loan.granted",
        json!({
            "id": loan_id,
            "customer_id": customer_id,
            "amount_cents": amount_cents,
            "due_at": due_at,
            "note": note,
            "from_cash": from_cash,
            "created_at": now,
            "device_id": store.device_id,
        }),
    )?;
    if let Some(session_id) = session {
        store.emit(
            "cash.moved",
            json!({
                "id": Uuid::now_v7().to_string(),
                "session_id": session_id,
                "kind": "out",
                "amount_cents": amount_cents,
                "reason": format!("Préstamo a {customer_name}"),
                "created_at": now,
                "device_id": store.device_id,
            }),
        )?;
    }
    Ok(json!({"id": loan_id}))
}

/// Registra un abono a un préstamo. No puede pasar del saldo pendiente.
/// Con `to_cash`, entra a la caja abierta de este equipo.
pub fn add_loan_payment(
    store: &mut Store,
    loan_id: &str,
    amount_cents: i64,
    method: &str,
    note: &str,
    to_cash: bool,
) -> Result<Value> {
    if amount_cents <= 0 {
        return Err(Error::msg("El abono debe ser mayor que cero."));
    }
    let (amount, customer_name, paid): (i64, String, i64) = store
        .conn
        .query_row(
            "SELECT l.amount_cents, c.name,
                    COALESCE((SELECT SUM(p.amount_cents) FROM loan_payments p WHERE p.loan_id = l.id), 0)
             FROM loans l JOIN customers c ON c.id = l.customer_id WHERE l.id = ?1",
            params![loan_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| Error::msg("El préstamo no existe."))?;
    let balance = amount - paid;
    if balance <= 0 {
        return Err(Error::msg("Este préstamo ya está liquidado."));
    }
    if amount_cents > balance {
        return Err(Error::msg(format!(
            "El abono es mayor al saldo pendiente ({}).",
            balance
        )));
    }
    let session = if to_cash {
        Some(
            open_session(store)?
                .ok_or_else(|| Error::msg("No hay caja abierta."))?
                .0,
        )
    } else {
        None
    };
    let payment_id = Uuid::now_v7().to_string();
    let now = now_ms();
    store.emit(
        "loan.payment",
        json!({
            "id": payment_id,
            "loan_id": loan_id,
            "amount_cents": amount_cents,
            "method": method,
            "note": note,
            "created_at": now,
            "device_id": store.device_id,
        }),
    )?;
    if let Some(session_id) = session {
        store.emit(
            "cash.moved",
            json!({
                "id": Uuid::now_v7().to_string(),
                "session_id": session_id,
                "kind": "in",
                "amount_cents": amount_cents,
                "reason": format!("Abono de préstamo: {customer_name}"),
                "created_at": now,
                "device_id": store.device_id,
            }),
        )?;
    }
    Ok(json!({"id": payment_id, "balance_cents": balance - amount_cents}))
}
