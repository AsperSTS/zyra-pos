//! Bitácora de cambios y normalizaciones (`import_changes`).
//! Registra qué había, qué quedó y la regla aplicada (R5, R8, etc.).

use std::collections::HashMap;

use pos_core::text::{clean, upper};
use pos_core::{CoreError, Result};
use rusqlite::{params, Connection};

use super::normalize::{float_to_milli, to_cents};
use super::source::Exact;

pub struct Change<'a> {
    pub table: &'a str,
    pub row_ref: &'a str,
    pub field: &'a str,
    pub before: Option<&'a str>,
    pub after: Option<&'a str>,
    pub rule: &'a str,
}

impl<'a> Change<'a> {
    pub fn new(
        table: &'a str,
        row_ref: &'a str,
        field: &'a str,
        before: Option<&'a str>,
        after: Option<&'a str>,
        rule: &'a str,
    ) -> Self {
        Self {
            table,
            row_ref,
            field,
            before,
            after,
            rule,
        }
    }
}

#[derive(Debug, Default)]
pub struct ChangesTracker {
    pub counts: HashMap<String, usize>,
}

impl ChangesTracker {
    pub fn init_table(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS import_changes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                table_name TEXT NOT NULL,
                row_ref TEXT NOT NULL,
                field TEXT NOT NULL,
                before TEXT,
                after TEXT,
                rule TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS ix_import_changes_rule ON import_changes(rule);",
        )
        .map_err(|e| CoreError::msg(e.to_string()))
    }

    pub fn record(&mut self, conn: &Connection, change: Change<'_>) -> Result<()> {
        conn.execute(
            "INSERT INTO import_changes (table_name, row_ref, field, before, after, rule)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                change.table,
                change.row_ref,
                change.field,
                change.before,
                change.after,
                change.rule,
            ],
        )
        .map_err(|e| CoreError::msg(e.to_string()))?;
        *self.counts.entry(change.rule.to_string()).or_insert(0) += 1;
        Ok(())
    }

    pub fn money(
        &mut self,
        conn: &Connection,
        table: &str,
        row_ref: &str,
        field: &str,
        value: Option<Exact>,
    ) -> Result<Option<i64>> {
        let Some((mantissa, scale)) = value else {
            return Ok(None);
        };
        let rounded = to_cents(mantissa, scale)
            .ok_or_else(|| CoreError::msg(format!("{table}.{field} fuera de rango")))?;
        if rounded.rounded {
            self.record(
                conn,
                Change::new(
                    table,
                    row_ref,
                    field,
                    Some(&format!("{mantissa}e{scale}")),
                    Some(&rounded.value.to_string()),
                    "redondeo_a_centavos",
                ),
            )?;
        }
        Ok(Some(rounded.value))
    }

    pub fn qty_float(
        &mut self,
        conn: &Connection,
        table: &str,
        row_ref: &str,
        field: &str,
        value: Option<f64>,
    ) -> Result<Option<i64>> {
        let Some(v) = value else {
            return Ok(None);
        };
        let rounded = float_to_milli(v)
            .ok_or_else(|| CoreError::msg(format!("{table}.{field} no convertible")))?;
        if rounded.rounded {
            self.record(
                conn,
                Change::new(
                    table,
                    row_ref,
                    field,
                    Some(&format!("{v}")),
                    Some(&rounded.value.to_string()),
                    "redondeo_a_milesimas",
                ),
            )?;
        }
        Ok(Some(rounded.value))
    }

    pub fn text(
        &mut self,
        conn: &Connection,
        table: &str,
        row_ref: &str,
        field: &str,
        value: &str,
        keep_case: bool,
    ) -> Result<String> {
        let original = value.to_string();
        let new = if keep_case {
            clean(&original)
        } else {
            upper(&original)
        };
        if new != original {
            let rule = if keep_case {
                "texto_limpio"
            } else {
                "texto_mayusculas"
            };
            self.record(
                conn,
                Change::new(table, row_ref, field, Some(&original), Some(&new), rule),
            )?;
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rastreo_de_cambios_registra_en_sqlite() {
        let conn = Connection::open_in_memory().unwrap();
        ChangesTracker::init_table(&conn).unwrap();
        let mut tracker = ChangesTracker::default();

        let norm_name = tracker
            .text(&conn, "products", "1", "name", " coca cola ", false)
            .unwrap();
        assert_eq!(norm_name, "COCA COLA"); // R5
        assert_eq!(tracker.counts.get("texto_mayusculas"), Some(&1));

        let norm_money = tracker
            .money(&conn, "products", "1", "price", Some((35, -3)))
            .unwrap();
        assert_eq!(norm_money, Some(4)); // R3
        assert_eq!(tracker.counts.get("redondeo_a_centavos"), Some(&1));

        let norm_qty = tracker
            .qty_float(&conn, "products", "1", "qty", Some(0.000099999997))
            .unwrap();
        assert_eq!(norm_qty, Some(0)); // R2
        assert_eq!(tracker.counts.get("redondeo_a_milesimas"), Some(&1));

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM import_changes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 3);
    }
}
