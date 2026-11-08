//! Sistema de migraciones versionadas de SQLite usando `PRAGMA user_version`.
//!
//! Cada migración se ejecuta dentro de su propia transacción.
//! Si falla, la transacción revierte y la versión no se incrementa.

use rusqlite::Connection;

pub const MIGRATIONS: &[(&str, &str)] = &[
    ("M001_esquema_v2", SCHEMA_V2),
    ("M002_orders", SCHEMA_ORDERS),
    ("M003_promotions", SCHEMA_PROMOTIONS),
    ("M004_proyecciones_conmutativas", SCHEMA_CONMUTATIVIDAD),
    (
        "M005_quarantine_determinista",
        SCHEMA_QUARANTINE_DETERMINISTA,
    ),
    ("M006_indices_rendimiento", SCHEMA_INDICES_RENDIMIENTO),
];

const SCHEMA_V2: &str = r#"
-- Metadatos del almacén local
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Registro inmutable de hechos (Event Sourcing)
CREATE TABLE IF NOT EXISTS events (
    id          TEXT PRIMARY KEY,
    device_id   TEXT NOT NULL,
    store_id    TEXT NOT NULL DEFAULT '',
    seq         INTEGER NOT NULL,
    hlc         TEXT NOT NULL,
    kind        TEXT NOT NULL,
    schema_ver  INTEGER NOT NULL DEFAULT 2,
    actor_id    TEXT NOT NULL DEFAULT '',
    payload     TEXT NOT NULL,
    prev_hash   TEXT NOT NULL DEFAULT '',
    hash        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    applied     INTEGER NOT NULL DEFAULT 0,
    UNIQUE(device_id, seq)
);
CREATE INDEX IF NOT EXISTS ix_events_hlc   ON events(hlc);
CREATE INDEX IF NOT EXISTS ix_events_kind  ON events(kind);
CREATE INDEX IF NOT EXISTS ix_events_store ON events(store_id);

-- Detección de bifurcaciones en secuencias de eventos
CREATE TABLE IF NOT EXISTS event_conflicts (
    id          TEXT PRIMARY KEY,
    device_id   TEXT NOT NULL,
    seq         INTEGER NOT NULL,
    existing_id TEXT NOT NULL,
    incoming_id TEXT NOT NULL,
    detected_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_event_conflicts_device ON event_conflicts(device_id, seq);

-- Catálogo de productos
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
    sat_key         TEXT,
    sat_unit        TEXT,
    updated_hlc     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_products_barcode  ON products(barcode);
CREATE INDEX IF NOT EXISTS ix_products_search   ON products(search_name);
CREATE INDEX IF NOT EXISTS ix_products_internal ON products(internal_code);

-- Códigos de barras asociados
CREATE TABLE IF NOT EXISTS product_barcodes (
    product_id TEXT NOT NULL,
    barcode    TEXT NOT NULL,
    label      TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (product_id, barcode)
);
CREATE INDEX IF NOT EXISTS ix_pb_barcode ON product_barcodes(barcode);

-- Relojes lógicos por campo para resolución LWW determinista
CREATE TABLE IF NOT EXISTS product_fields_hlc (
    product_id  TEXT NOT NULL,
    field_name  TEXT NOT NULL,
    hlc         TEXT NOT NULL,
    PRIMARY KEY (product_id, field_name)
);

-- Unidades de medida
CREATE TABLE IF NOT EXISTS units (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL,
    symbol           TEXT NOT NULL,
    allow_fractional INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO units (id, name, symbol, allow_fractional) VALUES
    ('PZA', 'Pieza', 'PZA', 0),
    ('PIEZA', 'Pieza', 'PZA', 0),
    ('KG', 'Kilogramo', 'KG', 1),
    ('G', 'Gramo', 'G', 1),
    ('L', 'Litro', 'L', 1),
    ('ML', 'Mililitro', 'ML', 1),
    ('M', 'Metro', 'M', 1),
    ('CM', 'Centímetro', 'CM', 1);

-- Vista para auditar conflictos de códigos duplicados concurrentes (R57)
CREATE VIEW IF NOT EXISTS code_conflicts AS
SELECT barcode, COUNT(DISTINCT product_id) as product_count
FROM (
    SELECT id AS product_id, barcode FROM products WHERE barcode != '' AND barcode IS NOT NULL AND active = 1
    UNION ALL
    SELECT product_id, barcode FROM product_barcodes
)
GROUP BY barcode
HAVING product_count > 1;

-- Historial y programación de precios
CREATE TABLE IF NOT EXISTS price_changes (
    id              TEXT PRIMARY KEY,
    product_id      TEXT NOT NULL,
    price_cents     INTEGER NOT NULL,
    old_price_cents INTEGER NOT NULL,
    strategy        TEXT NOT NULL,
    reason          TEXT NOT NULL DEFAULT '',
    created_at      INTEGER NOT NULL,
    device_id       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_price_changes_product ON price_changes(product_id);

CREATE TABLE IF NOT EXISTS price_schedules (
    schedule_id           TEXT PRIMARY KEY,
    product_id            TEXT NOT NULL,
    scheduled_price_cents INTEGER NOT NULL,
    effective_at          INTEGER NOT NULL,
    apply_mode            TEXT NOT NULL,
    reason                TEXT NOT NULL DEFAULT '',
    cancelled             INTEGER NOT NULL DEFAULT 0,
    created_at            INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_price_schedules_product ON price_schedules(product_id);

-- Movimientos de stock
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

-- Clientes
CREATE TABLE IF NOT EXISTS customers (
    id                 TEXT PRIMARY KEY,
    name               TEXT NOT NULL,
    phone              TEXT NOT NULL DEFAULT '',
    credit_limit_cents INTEGER NOT NULL DEFAULT 0,
    has_credit         INTEGER NOT NULL DEFAULT 0,
    tax_id             TEXT,
    tax_name           TEXT,
    tax_zip            TEXT,
    tax_regime         TEXT,
    note               TEXT NOT NULL DEFAULT '',
    updated_hlc        TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_customers_name ON customers(name);

-- Ventas
CREATE TABLE IF NOT EXISTS sales (
    id              TEXT PRIMARY KEY,
    folio           TEXT NOT NULL,
    sale_number     INTEGER NOT NULL DEFAULT 0,
    device_id       TEXT NOT NULL,
    cash_session_id TEXT,
    customer_id     TEXT,
    order_id        TEXT,
    created_at      INTEGER NOT NULL,
    subtotal_cents  INTEGER NOT NULL,
    discount_cents  INTEGER NOT NULL DEFAULT 0,
    total_cents     INTEGER NOT NULL,
    paid_cents      INTEGER NOT NULL DEFAULT 0,
    change_cents    INTEGER NOT NULL DEFAULT 0,
    payment_method  TEXT NOT NULL DEFAULT 'efectivo',
    status          TEXT NOT NULL DEFAULT 'cerrada',
    note            TEXT NOT NULL DEFAULT '',
    cancel_reason   TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_sales_date    ON sales(created_at);
CREATE INDEX IF NOT EXISTS ix_sales_device  ON sales(device_id);
CREATE INDEX IF NOT EXISTS ix_sales_session ON sales(cash_session_id);

-- Partidas de venta
CREATE TABLE IF NOT EXISTS sale_items (
    id                    TEXT PRIMARY KEY,
    sale_id               TEXT NOT NULL,
    product_id            TEXT,
    code                  TEXT NOT NULL DEFAULT '',
    name                  TEXT NOT NULL,
    unit                  TEXT NOT NULL DEFAULT 'PIEZA',
    qty_milli             INTEGER NOT NULL,
    list_price_cents      INTEGER NOT NULL DEFAULT 0,
    unit_price_cents      INTEGER NOT NULL,
    unit_cost_cents       INTEGER,
    discount_cents        INTEGER NOT NULL DEFAULT 0,
    subtotal_cents        INTEGER NOT NULL,
    price_override_reason TEXT,
    promo_id              TEXT,
    tax_rate_bp           INTEGER
);
CREATE INDEX IF NOT EXISTS ix_sale_items_sale ON sale_items(sale_id);
CREATE INDEX IF NOT EXISTS ix_sale_items_prod ON sale_items(product_id);

-- Pagos por venta
CREATE TABLE IF NOT EXISTS sale_payments (
    id           TEXT PRIMARY KEY,
    sale_id      TEXT NOT NULL,
    method       TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    reference    TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_sale_payments_sale ON sale_payments(sale_id);

-- Cancelaciones de venta
CREATE TABLE IF NOT EXISTS sale_cancellations (
    sale_id        TEXT PRIMARY KEY,
    cancel_id      TEXT NOT NULL,
    reason         TEXT NOT NULL,
    restored_stock INTEGER NOT NULL DEFAULT 1,
    created_at     INTEGER NOT NULL,
    device_id      TEXT NOT NULL
);

-- Devoluciones y reembolsos
CREATE TABLE IF NOT EXISTS sale_refunds (
    refund_id    TEXT PRIMARY KEY,
    sale_id      TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    method       TEXT NOT NULL,
    note         TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_sale_refunds_sale ON sale_refunds(sale_id);

CREATE TABLE IF NOT EXISTS sale_refund_lines (
    id           TEXT PRIMARY KEY,
    refund_id    TEXT NOT NULL,
    sale_item_id TEXT,
    product_id   TEXT,
    qty_milli    INTEGER NOT NULL,
    amount_cents INTEGER NOT NULL,
    restocked    INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS ix_sale_refund_lines_refund ON sale_refund_lines(refund_id);
CREATE INDEX IF NOT EXISTS ix_sale_refund_lines_item   ON sale_refund_lines(sale_item_id);

-- Créditos
CREATE TABLE IF NOT EXISTS credits (
    credit_id          TEXT PRIMARY KEY,
    customer_id        TEXT NOT NULL,
    sale_id            TEXT,
    term_type          TEXT NOT NULL DEFAULT 'flexible',
    principal_cents    INTEGER NOT NULL,
    down_payment_cents INTEGER NOT NULL DEFAULT 0,
    installments_count INTEGER NOT NULL DEFAULT 1,
    frequency          TEXT NOT NULL DEFAULT 'quincenal',
    item_description   TEXT NOT NULL DEFAULT '',
    notes              TEXT NOT NULL DEFAULT '',
    created_at         INTEGER NOT NULL,
    device_id          TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_credits_customer ON credits(customer_id);

CREATE TABLE IF NOT EXISTS credit_installments (
    id              TEXT PRIMARY KEY,
    credit_id       TEXT NOT NULL,
    installment_num INTEGER NOT NULL,
    due_date        INTEGER,
    amount_cents    INTEGER NOT NULL,
    status          TEXT NOT NULL DEFAULT 'pending'
);
CREATE INDEX IF NOT EXISTS ix_credit_inst_credit ON credit_installments(credit_id);

CREATE TABLE IF NOT EXISTS credit_payments (
    payment_id      TEXT PRIMARY KEY,
    credit_id       TEXT NOT NULL,
    customer_id     TEXT NOT NULL,
    amount_cents    INTEGER NOT NULL,
    cash_session_id TEXT,
    method          TEXT NOT NULL DEFAULT 'efectivo',
    note            TEXT NOT NULL DEFAULT '',
    created_at      INTEGER NOT NULL,
    device_id       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_credit_payments_credit   ON credit_payments(credit_id);
CREATE INDEX IF NOT EXISTS ix_credit_payments_customer ON credit_payments(customer_id);

CREATE TABLE IF NOT EXISTS credit_adjustments (
    adjustment_id TEXT PRIMARY KEY,
    credit_id     TEXT NOT NULL,
    customer_id   TEXT NOT NULL,
    delta_cents   INTEGER NOT NULL,
    reason        TEXT NOT NULL,
    created_at    INTEGER NOT NULL,
    device_id     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_credit_adj_credit ON credit_adjustments(credit_id);

-- Sesiones y arqueos de caja
CREATE TABLE IF NOT EXISTS cash_sessions (
    id               TEXT PRIMARY KEY,
    device_id        TEXT NOT NULL,
    cashier_id       TEXT NOT NULL DEFAULT '',
    opened_at        INTEGER NOT NULL,
    opening_cents    INTEGER NOT NULL,
    closed_at        INTEGER,
    counted_cents    INTEGER,
    expected_cents   INTEGER,
    difference_cents INTEGER,
    note             TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_cash_device ON cash_sessions(device_id);

CREATE TABLE IF NOT EXISTS cash_closes (
    session_id       TEXT PRIMARY KEY,
    closed_by        TEXT NOT NULL,
    closed_at        INTEGER NOT NULL,
    declared_cents   INTEGER NOT NULL,
    expected_cents   INTEGER NOT NULL,
    difference_cents INTEGER NOT NULL,
    note             TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS cash_moves (
    id            TEXT PRIMARY KEY,
    session_id    TEXT NOT NULL,
    kind          TEXT NOT NULL,
    amount_cents  INTEGER NOT NULL,
    reason        TEXT NOT NULL,
    authorized_by TEXT,
    created_at    INTEGER NOT NULL,
    device_id     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_cash_moves_session ON cash_moves(session_id);

-- Gastos
CREATE TABLE IF NOT EXISTS expenses (
    id           TEXT PRIMARY KEY,
    session_id   TEXT,
    category     TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    recipient    TEXT,
    voided       INTEGER NOT NULL DEFAULT 0,
    void_reason  TEXT NOT NULL DEFAULT '',
    voided_by    TEXT,
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_expenses_date ON expenses(created_at);

-- Usuarios y auditoría
CREATE TABLE IF NOT EXISTS users (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    username   TEXT NOT NULL UNIQUE,
    role       TEXT NOT NULL,
    pin_hash   TEXT NOT NULL,
    active     INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions_log (
    session_id TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    device_id  TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    ended_at   INTEGER
);

-- Bloqueo local por intentos fallidos de autenticación (no es evento, no se sincroniza)
CREATE TABLE IF NOT EXISTS login_attempts (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    username   TEXT NOT NULL,
    success    INTEGER NOT NULL,
    attempt_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_login_attempts_user ON login_attempts(username, attempt_at);

-- Cuatro carritos pendientes locales por equipo (R27, no es evento, no se sincroniza)
CREATE TABLE IF NOT EXISTS pending_carts (
    cart_index INTEGER PRIMARY KEY,
    name       TEXT NOT NULL DEFAULT '',
    cart_json  TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Seguridad y aislamiento de dispositivos
CREATE TABLE IF NOT EXISTS device_revocations (
    device_id  TEXT PRIMARY KEY,
    revoked_by TEXT NOT NULL,
    reason     TEXT NOT NULL,
    revoked_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS quarantine (
    quarantine_id   TEXT PRIMARY KEY,
    device_id       TEXT NOT NULL,
    reason          TEXT NOT NULL,
    quarantined_at  INTEGER NOT NULL,
    status          TEXT NOT NULL DEFAULT 'quarantined',
    resolution_note TEXT NOT NULL DEFAULT ''
);

-- Ajustes de configuración del negocio
CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- Compatibilidad: pagos, préstamos y pares sincronizados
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
    secret      TEXT NOT NULL DEFAULT '',
    acked_seq   INTEGER NOT NULL DEFAULT 0,
    last_seen   INTEGER,
    last_result TEXT NOT NULL DEFAULT ''
);
"#;

const SCHEMA_ORDERS: &str = r#"
-- Pedidos y encargos (R68-R70)
CREATE TABLE IF NOT EXISTS orders (
    id                    TEXT PRIMARY KEY,
    kind                  TEXT NOT NULL,
    customer_id           TEXT NOT NULL,
    total_cents           INTEGER NOT NULL,
    initial_deposit_cents INTEGER NOT NULL DEFAULT 0,
    due_date              INTEGER,
    note                  TEXT NOT NULL DEFAULT '',
    created_at            INTEGER NOT NULL,
    device_id             TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_orders_customer ON orders(customer_id);
CREATE INDEX IF NOT EXISTS ix_orders_kind     ON orders(kind);
CREATE INDEX IF NOT EXISTS ix_orders_created  ON orders(created_at);

CREATE TABLE IF NOT EXISTS order_items (
    id                TEXT PRIMARY KEY,
    order_id          TEXT NOT NULL,
    product_id        TEXT,
    name              TEXT NOT NULL,
    qty_milli         INTEGER NOT NULL,
    unit_price_cents  INTEGER NOT NULL,
    subtotal_cents    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_order_items_order   ON order_items(order_id);
CREATE INDEX IF NOT EXISTS ix_order_items_product ON order_items(product_id);

CREATE TABLE IF NOT EXISTS order_deposits (
    id           TEXT PRIMARY KEY,
    order_id     TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    method       TEXT NOT NULL DEFAULT 'efectivo',
    note         TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL,
    device_id    TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_order_deposits_order ON order_deposits(order_id);

CREATE TABLE IF NOT EXISTS order_ready (
    order_id   TEXT PRIMARY KEY,
    ready_at   INTEGER NOT NULL,
    note       TEXT NOT NULL DEFAULT '',
    device_id  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS order_deliveries (
    order_id     TEXT PRIMARY KEY,
    delivered_at INTEGER NOT NULL,
    sale_id      TEXT,
    note         TEXT NOT NULL DEFAULT '',
    device_id    TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_order_deliveries_sale ON order_deliveries(sale_id);

CREATE TABLE IF NOT EXISTS order_cancellations (
    order_id            TEXT PRIMARY KEY,
    cancelled_at        INTEGER NOT NULL,
    reason              TEXT NOT NULL DEFAULT '',
    refund_amount_cents INTEGER NOT NULL DEFAULT 0,
    device_id           TEXT NOT NULL DEFAULT ''
);
"#;

const SCHEMA_PROMOTIONS: &str = r#"
-- Promociones (R71)
CREATE TABLE IF NOT EXISTS promotions (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL,
    rule_payload  TEXT NOT NULL,
    start_at      INTEGER,
    end_at        INTEGER,
    created_at    INTEGER NOT NULL,
    device_id     TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_promotions_kind ON promotions(kind);
CREATE INDEX IF NOT EXISTS ix_promotions_created ON promotions(created_at);

CREATE TABLE IF NOT EXISTS promotion_products (
    promo_id    TEXT NOT NULL,
    product_id  TEXT NOT NULL,
    PRIMARY KEY (promo_id, product_id)
);
CREATE INDEX IF NOT EXISTS ix_promotion_products_prod ON promotion_products(product_id);

CREATE TABLE IF NOT EXISTS promotion_ends (
    promo_id    TEXT PRIMARY KEY,
    ended_at    INTEGER NOT NULL,
    reason      TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    device_id   TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS promotion_updates (
    event_id    TEXT PRIMARY KEY,
    promo_id    TEXT NOT NULL,
    fields      TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    device_id   TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_promotion_updates_promo ON promotion_updates(promo_id);

CREATE TABLE IF NOT EXISTS customer_special_prices (
    event_id            TEXT PRIMARY KEY,
    customer_id         TEXT NOT NULL,
    product_id          TEXT NOT NULL,
    special_price_cents INTEGER NOT NULL,
    created_at          INTEGER NOT NULL,
    device_id           TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS ix_cust_special_prices ON customer_special_prices(customer_id, product_id, created_at DESC);
"#;

const SCHEMA_CONMUTATIVIDAD: &str = r#"
-- Tablas de hechos inmutables para conmutatividad estricta (TS.2, B26)
CREATE TABLE IF NOT EXISTS expense_voids (
    expense_id  TEXT PRIMARY KEY,
    reason      TEXT NOT NULL DEFAULT '',
    voided_by   TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    hlc         TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_expense_voids_hlc ON expense_voids(hlc);

CREATE TABLE IF NOT EXISTS price_schedule_cancellations (
    id          TEXT PRIMARY KEY,
    schedule_id TEXT NOT NULL DEFAULT '',
    product_id  TEXT NOT NULL DEFAULT '',
    reason      TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    hlc         TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_psc_sched ON price_schedule_cancellations(schedule_id);
CREATE INDEX IF NOT EXISTS ix_psc_prod  ON price_schedule_cancellations(product_id);

CREATE TABLE IF NOT EXISTS barcode_removals (
    product_id TEXT NOT NULL,
    barcode    TEXT NOT NULL,
    hlc        TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (product_id, barcode)
);

CREATE TABLE IF NOT EXISTS code_conflict_resolutions (
    conflict_id       TEXT PRIMARY KEY,
    barcode           TEXT NOT NULL,
    chosen_product_id TEXT NOT NULL,
    hlc               TEXT NOT NULL,
    created_at        INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ix_ccr_barcode ON code_conflict_resolutions(barcode);

CREATE TABLE IF NOT EXISTS session_ends (
    session_id TEXT PRIMARY KEY,
    ended_at   INTEGER NOT NULL,
    hlc        TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS user_fields_hlc (
    user_id    TEXT NOT NULL,
    field_name TEXT NOT NULL,
    hlc        TEXT NOT NULL,
    PRIMARY KEY (user_id, field_name)
);

-- Columna hlc en settings para LWW monotónico
ALTER TABLE settings ADD COLUMN hlc TEXT NOT NULL DEFAULT '';
"#;

const SCHEMA_QUARANTINE_DETERMINISTA: &str = r#"
-- TS.3 / B28: Cuarentena determinista con event_json separado y resoluciones inmutables
ALTER TABLE quarantine ADD COLUMN event_json TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS quarantine_resolutions (
    quarantine_id   TEXT PRIMARY KEY,
    device_id       TEXT NOT NULL DEFAULT '',
    action          TEXT NOT NULL,
    resolution_note TEXT NOT NULL DEFAULT '',
    resolved_by     TEXT NOT NULL DEFAULT '',
    hlc             TEXT NOT NULL DEFAULT '',
    created_at      INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS ix_qr_quarantine ON quarantine_resolutions(quarantine_id);
"#;

const SCHEMA_INDICES_RENDIMIENTO: &str = r#"
-- TS.6 / B36: Índices de rendimiento para consultas frecuentes
CREATE INDEX IF NOT EXISTS idx_sales_customer ON sales(customer_id);
CREATE INDEX IF NOT EXISTS idx_stock_moves_prod_hlc ON stock_moves(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_stock_moves_prod_created ON stock_moves(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_price_changes_prod_hlc ON price_changes(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_price_changes_prod_created ON price_changes(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_sale_payments_sale ON sale_payments(sale_id, method);
"#;

/// Ejecuta las migraciones pendientes en orden según `PRAGMA user_version`.
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let current_version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    for (idx, (_name, sql)) in MIGRATIONS.iter().enumerate() {
        let target_version = (idx + 1) as u32;
        if target_version > current_version {
            conn.execute_batch(sql)?;
            conn.pragma_update(None, "user_version", target_version)?;
        }
    }
    Ok(())
}

pub fn seed_default_units(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "INSERT OR IGNORE INTO units (id, name, symbol, allow_fractional) VALUES
            ('PZA', 'Pieza', 'PZA', 0),
            ('PIEZA', 'Pieza', 'PZA', 0),
            ('KG', 'Kilogramo', 'KG', 1),
            ('G', 'Gramo', 'G', 1),
            ('L', 'Litro', 'L', 1),
            ('ML', 'Mililitro', 'ML', 1),
            ('M', 'Metro', 'M', 1),
            ('CM', 'Centímetro', 'CM', 1);",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
