//! Filas de Eleventa ya tipadas: departamentos, productos, ventas, turnos, movimientos y devoluciones.
//! Las columnas se buscan por nombre; si falta una, la migración falla con error claro.

use crate::fdb::{FdbError, FdbFile, Timestamp, Value};

/// Dinero o cantidad exacta del FDB: `mantissa * 10^scale`.
pub type Exact = (i64, i8);

#[derive(Debug, Clone, PartialEq)]
pub struct Department {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Product {
    pub id: i64,
    pub code: String,
    pub description: String,
    pub cost: Option<Exact>,
    pub price: Option<Exact>,
    pub dept: Option<i64>,
    pub stock_min: Option<f64>,
    pub deleted: bool,
    pub checked_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Balance {
    pub product_id: i64,
    pub quantity: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SaleTicket {
    pub id: i64,
    pub folio: i64,
    pub total: Option<Exact>,
    pub payment: Option<Exact>,
    pub is_open: bool,
    pub is_cancelled: bool,
    pub payment_method: String,
    pub notes: String,
    pub cashier_id: Option<i64>,
    pub date: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SaleTicketArticle {
    pub id: i64,
    pub ticket_id: i64,
    pub product_code: String,
    pub product_name: String,
    pub quantity: Option<f64>,
    pub list_price: Option<Exact>,
    pub unit_price: Option<Exact>,
    pub total: Option<Exact>,
    pub profit: Option<Exact>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockHistory {
    pub id: i64,
    pub product_id: i64,
    pub description: String,
    pub quantity: Option<f64>,
    pub qty_before: Option<f64>,
    pub unit_cost: Option<Exact>,
    pub when_was: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shift {
    pub id: i64,
    pub cashier_id: Option<i64>,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub initial_money: Option<Exact>,
    pub closing_cash: Option<Exact>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CashMovement {
    pub id: i64,
    pub shift_id: i64,
    pub when_was: Option<Timestamp>,
    pub move_type: String,
    pub amount: Option<Exact>,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Refund {
    pub id: i64,
    pub ticket_id: i64,
    pub returned_at: Option<Timestamp>,
    pub total_returned: Option<Exact>,
    pub cashier: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub full_name: String,
}

/// Índice de una columna por nombre dentro de `cols`.
fn col(cols: &[String], name: &str) -> Result<usize, FdbError> {
    cols.iter()
        .position(|c| c == name)
        .ok_or_else(|| FdbError::new(format!("Eleventa: falta la columna {name}")))
}

fn text(v: Option<&Value>) -> String {
    if let Some(Value::Text(t)) = v {
        t.clone()
    } else {
        String::new()
    }
}

fn int(v: Option<&Value>) -> Option<i64> {
    if let Some(Value::Int(i)) = v {
        Some(*i)
    } else {
        None
    }
}

/// Dinero exacto: escala 0 (entero) o `Decimal`. Cualquier otro tipo es un dato que no se entiende.
fn exact(v: Option<&Value>) -> Result<Option<Exact>, FdbError> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Int(i)) => Ok(Some((*i, 0))),
        Some(Value::Decimal { mantissa, scale }) => Ok(Some((*mantissa, *scale))),
        Some(otro) => Err(FdbError::new(format!(
            "dinero con tipo inesperado: {otro:?}"
        ))),
    }
}

fn float(v: Option<&Value>) -> Result<Option<f64>, FdbError> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Float(f)) => Ok(Some(*f)),
        Some(otro) => Err(FdbError::new(format!(
            "cantidad con tipo inesperado: {otro:?}"
        ))),
    }
}

fn timestamp(v: Option<&Value>) -> Option<Timestamp> {
    if let Some(Value::Timestamp(ts)) = v {
        Some(*ts)
    } else {
        None
    }
}

fn is_truthy(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Int(1)))
        || matches!(v, Some(Value::Text(t)) if t.eq_ignore_ascii_case("t") || t == "1")
}

pub fn departments(db: &FdbFile) -> Result<Vec<Department>, FdbError> {
    let (cols, rows) = db.read_table("DEPARTAMENTOS")?;
    let (id, name) = (col(&cols, "ID")?, col(&cols, "NOMBRE")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(Department {
            id: int(row.get(id)).ok_or_else(|| FdbError::new("DEPARTAMENTOS.ID no es entero"))?,
            name: text(row.get(name)),
        });
    }
    Ok(out)
}

pub fn products(db: &FdbFile) -> Result<Vec<Product>, FdbError> {
    let (cols, rows) = db.read_table("PRODUCTOS")?;
    let idx = |n: &str| col(&cols, n);
    let (id, code, desc) = (idx("ID")?, idx("CODIGO")?, idx("DESCRIPCION")?);
    let (cost, price, dept) = (idx("PCOSTO")?, idx("PVENTA")?, idx("DEPT")?);
    let (stock_min, deleted, checked) =
        (idx("DINVMINIMO")?, idx("ELIMINADO_EN")?, idx("CHECADO_EN")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(Product {
            id: int(row.get(id)).ok_or_else(|| FdbError::new("PRODUCTOS.ID no es entero"))?,
            code: text(row.get(code)),
            description: text(row.get(desc)),
            cost: exact(row.get(cost))?,
            price: exact(row.get(price))?,
            dept: int(row.get(dept)),
            stock_min: float(row.get(stock_min))?,
            deleted: !matches!(row.get(deleted), None | Some(Value::Null)),
            checked_at: timestamp(row.get(checked)),
        });
    }
    Ok(out)
}

pub fn balances(db: &FdbFile) -> Result<Vec<Balance>, FdbError> {
    let (cols, rows) = db.read_table("INVENTARIO_BALANCES")?;
    let (pid, qty) = (col(&cols, "PRODUCTO_ID")?, col(&cols, "CANTIDAD_ACTUAL")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(Balance {
            product_id: int(row.get(pid))
                .ok_or_else(|| FdbError::new("PRODUCTO_ID no es entero"))?,
            quantity: float(row.get(qty))?,
        });
    }
    Ok(out)
}

pub fn sales(db: &FdbFile) -> Result<Vec<SaleTicket>, FdbError> {
    let (cols, rows) = db.read_table("VENTATICKETS")?;
    let idx = |n: &str| col(&cols, n);
    let (id, folio, total, pago) = (idx("ID")?, idx("FOLIO")?, idx("TOTAL")?, idx("PAGO_CON")?);
    let (abierto, cancelado, forma) = (
        idx("ESTA_ABIERTO")?,
        idx("ESTA_CANCELADO")?,
        idx("FORMA_PAGO")?,
    );
    let (notas, cajero) = (idx("NOTAS")?, idx("CAJERO_ID")?);
    let (vendido, pagado, creado) = (idx("VENDIDO_EN")?, idx("PAGADO_EN")?, idx("CREADO_EN")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        let date = timestamp(row.get(vendido))
            .or_else(|| timestamp(row.get(pagado)))
            .or_else(|| timestamp(row.get(creado)));
        out.push(SaleTicket {
            id: int(row.get(id)).ok_or_else(|| FdbError::new("VENTATICKETS.ID no es entero"))?,
            folio: int(row.get(folio)).unwrap_or(0),
            total: exact(row.get(total))?,
            payment: exact(row.get(pago))?,
            is_open: is_truthy(row.get(abierto)),
            is_cancelled: is_truthy(row.get(cancelado)),
            payment_method: text(row.get(forma)),
            notes: text(row.get(notas)),
            cashier_id: int(row.get(cajero)),
            date,
        });
    }
    Ok(out)
}

pub fn sale_articles(db: &FdbFile) -> Result<Vec<SaleTicketArticle>, FdbError> {
    let (cols, rows) = db.read_table("VENTATICKETS_ARTICULOS")?;
    let idx = |n: &str| col(&cols, n);
    let (id, ticket_id, code) = (idx("ID")?, idx("TICKET_ID")?, idx("PRODUCTO_CODIGO")?);
    let (name, qty, list_price) = (
        idx("PRODUCTO_NOMBRE")?,
        idx("CANTIDAD")?,
        idx("PRECIO_USADO")?,
    );
    let (final_price, total, profit) = (
        idx("PRECIO_FINAL")?,
        idx("TOTAL_ARTICULO")?,
        idx("GANANCIA")?,
    );
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(SaleTicketArticle {
            id: int(row.get(id))
                .ok_or_else(|| FdbError::new("VENTATICKETS_ARTICULOS.ID no es entero"))?,
            ticket_id: int(row.get(ticket_id)).unwrap_or(0),
            product_code: text(row.get(code)),
            product_name: text(row.get(name)),
            quantity: float(row.get(qty))?,
            list_price: exact(row.get(list_price))?,
            unit_price: exact(row.get(final_price))?,
            total: exact(row.get(total))?,
            profit: exact(row.get(profit))?,
        });
    }
    Ok(out)
}

pub fn stock_history(db: &FdbFile) -> Result<Vec<StockHistory>, FdbError> {
    let (cols, rows) = db.read_table("INVENTARIO_HISTORIAL")?;
    let idx = |n: &str| col(&cols, n);
    let (id, pid, desc) = (idx("ID")?, idx("PRODUCTO_ID")?, idx("DESCRIPCION")?);
    let (qty, before, cost, when) = (
        idx("CANTIDAD")?,
        idx("CANTIDAD_ANTERIOR")?,
        idx("COSTO_UNITARIO")?,
        idx("CUANDO_FUE")?,
    );
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(StockHistory {
            id: int(row.get(id))
                .ok_or_else(|| FdbError::new("INVENTARIO_HISTORIAL.ID no es entero"))?,
            product_id: int(row.get(pid)).unwrap_or(0),
            description: text(row.get(desc)),
            quantity: float(row.get(qty))?,
            qty_before: float(row.get(before))?,
            unit_cost: exact(row.get(cost))?,
            when_was: timestamp(row.get(when)),
        });
    }
    Ok(out)
}

pub fn shifts(db: &FdbFile) -> Result<Vec<Shift>, FdbError> {
    let (cols, rows) = db.read_table("TURNOS")?;
    let idx = |n: &str| col(&cols, n);
    let (id, cajero, inicio) = (idx("ID")?, idx("ID_CAJERO")?, idx("INICIO_EN")?);
    let (termino, inicial, cierre) = (
        idx("TERMINO_EN")?,
        idx("DINERO_INICIAL")?,
        idx("EFECTIVO_AL_CIERRE")?,
    );
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(Shift {
            id: int(row.get(id)).ok_or_else(|| FdbError::new("TURNOS.ID no es entero"))?,
            cashier_id: int(row.get(cajero)),
            started_at: timestamp(row.get(inicio)),
            ended_at: timestamp(row.get(termino)),
            initial_money: exact(row.get(inicial))?,
            closing_cash: exact(row.get(cierre))?,
        });
    }
    Ok(out)
}

pub fn cash_movements(db: &FdbFile) -> Result<Vec<CashMovement>, FdbError> {
    let (cols, rows) = db.read_table("CORTE_MOVIMIENTOS")?;
    let idx = |n: &str| col(&cols, n);
    let (id, turno, cuando) = (idx("ID")?, idx("ID_TURNO")?, idx("CUANDO_FUE")?);
    let (tipo, monto, desc) = (idx("TIPO")?, idx("MONTO")?, idx("DESCRIPCION")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(CashMovement {
            id: int(row.get(id))
                .ok_or_else(|| FdbError::new("CORTE_MOVIMIENTOS.ID no es entero"))?,
            shift_id: int(row.get(turno)).unwrap_or(0),
            when_was: timestamp(row.get(cuando)),
            move_type: text(row.get(tipo)),
            amount: exact(row.get(monto))?,
            description: text(row.get(desc)),
        });
    }
    Ok(out)
}

pub fn refunds(db: &FdbFile) -> Result<Vec<Refund>, FdbError> {
    let (cols, rows) = db.read_table("DEVOLUCIONES")?;
    let idx = |n: &str| col(&cols, n);
    let (id, ticket, cuando) = (idx("ID")?, idx("TICKET_ID")?, idx("DEVUELTO_EN")?);
    let (total, cajero) = (idx("TOTAL_DEVUELTO")?, idx("CAJERO")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(Refund {
            id: int(row.get(id)).ok_or_else(|| FdbError::new("DEVOLUCIONES.ID no es entero"))?,
            ticket_id: int(row.get(ticket)).unwrap_or(0),
            returned_at: timestamp(row.get(cuando)),
            total_returned: exact(row.get(total))?,
            cashier: text(row.get(cajero)),
        });
    }
    Ok(out)
}

pub fn users(db: &FdbFile) -> Result<Vec<User>, FdbError> {
    let (cols, rows) = db.read_table("USUARIOS")?;
    let idx = |n: &str| col(&cols, n);
    let (id, username, full_name) = (idx("ID")?, idx("USUARIO")?, idx("NOMBRE_COMPLETO")?);
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(User {
            id: int(row.get(id)).ok_or_else(|| FdbError::new("USUARIOS.ID no es entero"))?,
            username: text(row.get(username)),
            full_name: text(row.get(full_name)),
        });
    }
    Ok(out)
}
