//! Migraciones M002 a M006: pedidos, promociones, conmutatividad, cuarentena e índices. Solo texto SQL.

pub(super) const SCHEMA_ORDERS: &str = r#"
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

pub(super) const SCHEMA_PROMOTIONS: &str = r#"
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

pub(super) const SCHEMA_CONMUTATIVIDAD: &str = r#"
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

pub(super) const SCHEMA_QUARANTINE_DETERMINISTA: &str = r#"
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

pub(super) const SCHEMA_INDICES_RENDIMIENTO: &str = r#"
-- TS.6 / B36: Índices de rendimiento para consultas frecuentes
CREATE INDEX IF NOT EXISTS idx_sales_customer ON sales(customer_id);
CREATE INDEX IF NOT EXISTS idx_stock_moves_prod_hlc ON stock_moves(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_stock_moves_prod_created ON stock_moves(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_price_changes_prod_hlc ON price_changes(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_price_changes_prod_created ON price_changes(product_id, created_at);
CREATE INDEX IF NOT EXISTS idx_sale_payments_sale ON sale_payments(sale_id, method);
"#;

pub(super) const SCHEMA_CIERRE_SIN_CONTEO: &str = r#"
-- FIX4 / R38: el cierre sin conteo guarda `declared_cents = NULL`. La columna era NOT NULL y
-- el `INSERT OR IGNORE` de la proyección descartaba ese cierre en silencio: el turno quedaba
-- abierto para siempre. Se rehace la tabla con la columna opcional y se recuperan del log los
-- cierres sin conteo que se habían perdido.
CREATE TABLE cash_closes_v2 (
    session_id       TEXT PRIMARY KEY,
    closed_by        TEXT NOT NULL,
    closed_at        INTEGER NOT NULL,
    declared_cents   INTEGER,
    expected_cents   INTEGER NOT NULL,
    difference_cents INTEGER NOT NULL,
    note             TEXT NOT NULL DEFAULT ''
);
INSERT INTO cash_closes_v2
    SELECT session_id, closed_by, closed_at, declared_cents, expected_cents, difference_cents, note
    FROM cash_closes;
DROP TABLE cash_closes;
ALTER TABLE cash_closes_v2 RENAME TO cash_closes;
INSERT OR IGNORE INTO cash_closes
    (session_id, closed_by, closed_at, declared_cents, expected_cents, difference_cents, note)
    SELECT json_extract(e.payload, '$.session_id'),
           COALESCE(json_extract(e.payload, '$.closed_by'), e.actor_id, ''),
           COALESCE(json_extract(e.payload, '$.closed_at'), e.created_at),
           NULL,
           COALESCE(json_extract(e.payload, '$.expected_cents'), 0),
           COALESCE(json_extract(e.payload, '$.difference_cents'), 0),
           COALESCE(json_extract(e.payload, '$.note'), '')
    FROM events e
    WHERE e.kind = 'cash.closed' AND e.applied = 1
      AND json_extract(e.payload, '$.session_id') IS NOT NULL
      AND json_extract(e.payload, '$.declared_cents') IS NULL
      AND json_extract(e.payload, '$.counted_cents') IS NULL
    ORDER BY e.hlc;
"#;

/// M008: índices sin duplicados. Cada índice de más se actualiza en cada venta y cada
/// entrada de stock; en el i5-2400 y en los teléfonos eso es escritura a disco de sobra.
/// Se quitan los que repiten a otro o son su prefijo, y se agregan los dos que las
/// devoluciones y los saldos de cliente recorrían sin índice.
pub const SCHEMA_INDICES_SIN_DUPLICADOS: &str = r#"
DROP INDEX IF EXISTS idx_price_changes_prod_created;
DROP INDEX IF EXISTS idx_stock_moves_prod_created;
DROP INDEX IF EXISTS ix_price_changes_product;
DROP INDEX IF EXISTS ix_stock_product;
DROP INDEX IF EXISTS ix_sale_payments_sale;
CREATE INDEX IF NOT EXISTS ix_credits_sale ON credits(sale_id);
CREATE INDEX IF NOT EXISTS ix_credit_adj_customer ON credit_adjustments(customer_id);
"#;

/// M009: tabla de promociones eliminadas (`promo.deleted`).
pub const SCHEMA_PROMOTION_DELETES: &str = r#"
CREATE TABLE IF NOT EXISTS promotion_deletes (
    promo_id    TEXT PRIMARY KEY,
    deleted_at  INTEGER NOT NULL,
    created_at  INTEGER NOT NULL,
    device_id   TEXT NOT NULL DEFAULT ''
);
"#;
