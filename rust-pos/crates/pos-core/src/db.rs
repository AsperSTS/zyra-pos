//! Conexión y esquema SQLite.
//!
//! Decisiones deliberadas:
//! - El log (`events`) es la fuente de verdad.
//! - Las tablas de estado son proyecciones; se pueden borrar y reconstruir.
//! - No hay llaves foráneas en las proyecciones: los eventos pueden llegar en
//!   desorden y una venta puede referirse a un cliente que aún no llegó.
//! - Todo el dinero es entero en centavos. Las cantidades, en milésimas.

use rusqlite::Connection;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS events (
    id          TEXT PRIMARY KEY,
    device_id   TEXT NOT NULL,
    seq         INTEGER NOT NULL,
    hlc         TEXT NOT NULL,
    kind        TEXT NOT NULL,
    schema_ver  INTEGER NOT NULL DEFAULT 1,
    payload     TEXT NOT NULL,
    prev_hash   TEXT NOT NULL DEFAULT '',
    hash        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    applied     INTEGER NOT NULL DEFAULT 0,
    UNIQUE(device_id, seq)
);
CREATE INDEX IF NOT EXISTS ix_events_hlc  ON events(hlc);
CREATE INDEX IF NOT EXISTS ix_events_kind ON events(kind);

CREATE TABLE IF NOT EXISTS products (
    id              TEXT PRIMARY KEY,
    barcode         TEXT NOT NULL DEFAULT '',
    internal_code   TEXT,
    name            TEXT NOT NULL,
    search_name     TEXT NOT NULL DEFAULT '',
    category        TEXT NOT NULL DEFAULT '',
    price_cents     INTEGER NOT NULL,
    cost_cents      INTEGER,
    unit            TEXT NOT NULL DEFAULT 'PIEZA',
    stock_min_milli INTEGER NOT NULL DEFAULT 5000,
    active          INTEGER NOT NULL DEFAULT 1,
    updated_hlc     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_products_barcode ON products(barcode);
CREATE INDEX IF NOT EXISTS ix_products_search  ON products(search_name);
-- No es único: dos dispositivos pueden elegir "0001" sin conexión. En la caja
-- se resuelve como los códigos de barras duplicados: se elige cuál vender.
CREATE INDEX IF NOT EXISTS ix_products_internal ON products(internal_code);

CREATE TABLE IF NOT EXISTS product_barcodes (
    product_id TEXT NOT NULL,
    barcode    TEXT NOT NULL,
    label      TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (product_id, barcode)
);
CREATE INDEX IF NOT EXISTS ix_pb_barcode ON product_barcodes(barcode);

CREATE TABLE IF NOT EXISTS stock_moves (
    id          TEXT PRIMARY KEY,
    product_id  TEXT NOT NULL,
    delta_milli INTEGER NOT NULL,
    reason      TEXT NOT NULL,
    ref_id      TEXT,
    note        TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    device_id   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_stock_product ON stock_moves(product_id);

CREATE TABLE IF NOT EXISTS customers (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    phone       TEXT NOT NULL DEFAULT '',
    note        TEXT NOT NULL DEFAULT '',
    updated_hlc TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_customers_name ON customers(name);

CREATE TABLE IF NOT EXISTS sales (
    id             TEXT PRIMARY KEY,
    folio          TEXT NOT NULL,
    device_id      TEXT NOT NULL,
    created_at     INTEGER NOT NULL,
    subtotal_cents INTEGER NOT NULL,
    discount_cents INTEGER NOT NULL DEFAULT 0,
    total_cents    INTEGER NOT NULL,
    paid_cents     INTEGER NOT NULL DEFAULT 0,
    change_cents   INTEGER NOT NULL DEFAULT 0,
    payment_method TEXT NOT NULL,
    customer_id    TEXT,
    status         TEXT NOT NULL DEFAULT 'cerrada',
    note           TEXT NOT NULL DEFAULT '',
    cancel_reason  TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_sales_date   ON sales(created_at);
CREATE INDEX IF NOT EXISTS ix_sales_device ON sales(device_id);

CREATE TABLE IF NOT EXISTS sale_items (
    id               TEXT PRIMARY KEY,
    sale_id          TEXT NOT NULL,
    product_id       TEXT,
    code             TEXT NOT NULL DEFAULT '',
    name             TEXT NOT NULL,
    qty_milli        INTEGER NOT NULL,
    unit_price_cents INTEGER NOT NULL,
    unit_cost_cents  INTEGER,
    discount_cents   INTEGER NOT NULL DEFAULT 0,
    subtotal_cents   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_sale_items_sale ON sale_items(sale_id);
CREATE INDEX IF NOT EXISTS ix_sale_items_prod ON sale_items(product_id);

CREATE TABLE IF NOT EXISTS payments (
    id           TEXT PRIMARY KEY,
    customer_id  TEXT NOT NULL,
    sale_id      TEXT,
    amount_cents INTEGER NOT NULL,
    method       TEXT NOT NULL DEFAULT 'efectivo',
    note         TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_payments_customer ON payments(customer_id);

CREATE TABLE IF NOT EXISTS cash_sessions (
    id               TEXT PRIMARY KEY,
    device_id        TEXT NOT NULL,
    opened_at        INTEGER NOT NULL,
    opening_cents    INTEGER NOT NULL,
    closed_at        INTEGER,
    counted_cents    INTEGER,
    expected_cents   INTEGER,
    difference_cents INTEGER,
    note             TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_cash_device ON cash_sessions(device_id);

CREATE TABLE IF NOT EXISTS cash_moves (
    id           TEXT PRIMARY KEY,
    session_id   TEXT NOT NULL,
    kind         TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    reason       TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_cash_moves_session ON cash_moves(session_id);

CREATE TABLE IF NOT EXISTS expenses (
    id           TEXT PRIMARY KEY,
    category     TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    note         TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_expenses_date ON expenses(created_at);

CREATE TABLE IF NOT EXISTS loans (
    id           TEXT PRIMARY KEY,
    customer_id  TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    due_at       INTEGER,
    note         TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL,
    from_cash    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS ix_loans_customer ON loans(customer_id);

CREATE TABLE IF NOT EXISTS loan_payments (
    id           TEXT PRIMARY KEY,
    loan_id      TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    method       TEXT NOT NULL DEFAULT 'efectivo',
    note         TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_loan_payments_loan ON loan_payments(loan_id);

CREATE TABLE IF NOT EXISTS peers (
    device_id   TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    address     TEXT NOT NULL,
    last_seen   INTEGER,
    last_result TEXT NOT NULL DEFAULT ''
);
"#;

pub fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=FULL;
         PRAGMA foreign_keys=OFF;
         PRAGMA temp_store=MEMORY;",
    )?;
    Ok(())
}

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}
