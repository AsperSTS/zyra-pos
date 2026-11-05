//! Consultas de lectura para clientes.

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use crate::error::Result;
use crate::normalize;

pub fn list_customers(conn: &Connection, query: &str) -> Result<Vec<Value>> {
    let needle = normalize(query);
    let like = format!("%{needle}%");
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.phone, c.note,
            COALESCE((SELECT SUM(total_cents) FROM sales s
                      WHERE s.customer_id = c.id AND s.payment_method = 'fiado'
                        AND s.status = 'cerrada'
                        AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)), 0)
            - COALESCE((SELECT SUM(amount_cents) FROM payments p
                        WHERE p.customer_id = c.id), 0) AS balance_cents,
            (SELECT MAX(created_at) FROM sales s
             WHERE s.customer_id = c.id AND s.status = 'cerrada'
               AND NOT EXISTS (SELECT 1 FROM sale_cancellations sc WHERE sc.sale_id = s.id)) AS last_sale,
            c.tax_id, c.tax_name, c.tax_zip, c.tax_regime
         FROM customers c
         WHERE (?1 = '' OR c.name LIKE ?2 OR c.phone LIKE ?2)
         ORDER BY balance_cents DESC, c.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![needle, like], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "phone": row.get::<_, String>(2)?,
            "note": row.get::<_, String>(3)?,
            "balance_cents": row.get::<_, i64>(4)?,
            "last_sale": row.get::<_, Option<i64>>(5)?,
            "tax_id": row.get::<_, Option<String>>(6)?,
            "tax_name": row.get::<_, Option<String>>(7)?,
            "tax_zip": row.get::<_, Option<String>>(8)?,
            "tax_regime": row.get::<_, Option<String>>(9)?,
        }))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
