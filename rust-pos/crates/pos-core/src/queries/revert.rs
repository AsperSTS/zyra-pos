//! Reversión (R63): "ver cómo estaba" y vista previa de compensaciones. Solo lectura.
//!
//! Nunca se borra ni se reescribe un evento. La vista previa calcula qué
//! compensaciones emitiría `ops::revert_changes`; las ventas no se revierten aquí.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, Result};
use crate::model::Event;
use crate::queries::stock::get_current_stock;
use crate::store::Store;

/// Eventos que se pueden compensar (R63). Todo lo demás se cancela o devuelve.
pub const REVERTIBLE_KINDS: &[&str] = &[
    "price.changed",
    "product.updated",
    "product.upsert",
    "stock.adjusted",
    "stock.counted",
];

/// Campos de producto que no son datos propios del producto.
const NON_FIELDS: &[&str] = &["id", "product_id"];

/// Criterio para elegir qué cambios revertir. Exige al menos uno.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RevertFilter {
    pub actor_id: Option<String>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    #[serde(default)]
    pub event_ids: Vec<String>,
}

/// Un cambio concreto que la reversión dejaría en el estado actual.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RevertChange {
    /// `price`, `field` o `stock`.
    pub kind: String,
    pub product_id: String,
    pub product_name: String,
    pub field: String,
    pub current: Value,
    pub restored: Value,
    pub source_event_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RevertPlan {
    pub changes: Vec<RevertChange>,
    pub skipped: Vec<String>,
}

impl RevertPlan {
    /// Eventos originales que quedan deshechos, sin repetir y en orden estable.
    pub fn reverted_event_ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for id in self.changes.iter().flat_map(|c| &c.source_event_ids) {
            if seen.insert(id.clone()) {
                out.push(id.clone());
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotProduct {
    pub id: String,
    pub name: String,
    pub price_cents: i64,
    pub stock_milli: i64,
    pub active: bool,
}

/// Eventos ya deshechos por una reversión anterior (R63).
fn already_reverted(events: &[Event]) -> HashSet<String> {
    let mut set = HashSet::new();
    for ev in events.iter().filter(|e| e.kind == "revert.applied") {
        if let Some(ids) = ev
            .payload
            .get("reverted_event_ids")
            .and_then(Value::as_array)
        {
            set.extend(ids.iter().filter_map(Value::as_str).map(str::to_string));
        }
    }
    set
}

fn is_compensation(ev: &Event) -> bool {
    ev.payload.get("revert_id").is_some()
}

fn validate_filter(filter: &RevertFilter) -> Result<()> {
    if filter.actor_id.is_none()
        && filter.from_ms.is_none()
        && filter.to_ms.is_none()
        && filter.event_ids.is_empty()
    {
        return Err(CoreError::msg(
            "Indica qué revertir: un usuario, un rango de horas o eventos concretos.",
        ));
    }
    if let (Some(from), Some(to)) = (filter.from_ms, filter.to_ms) {
        if from > to {
            return Err(CoreError::msg("El rango de horas está al revés."));
        }
    }
    Ok(())
}

/// Las ventas y demás eventos fuera de la lista no se revierten aquí (R63).
fn validate_explicit_ids(events: &[Event], filter: &RevertFilter) -> Result<()> {
    for id in &filter.event_ids {
        let ev = events
            .iter()
            .find(|e| &e.id == id)
            .ok_or_else(|| CoreError::msg(format!("El evento {id} no existe.")))?;
        if !REVERTIBLE_KINDS.contains(&ev.kind.as_str()) {
            return Err(CoreError::msg(format!(
                "El evento '{}' no se revierte aquí: las ventas se cancelan o devuelven.",
                ev.kind
            )));
        }
    }
    Ok(())
}

fn matches_filter(ev: &Event, filter: &RevertFilter) -> bool {
    REVERTIBLE_KINDS.contains(&ev.kind.as_str())
        && filter.actor_id.as_ref().is_none_or(|a| &ev.actor_id == a)
        && filter.from_ms.is_none_or(|f| ev.created_at >= f)
        && filter.to_ms.is_none_or(|t| ev.created_at <= t)
        && (filter.event_ids.is_empty() || filter.event_ids.contains(&ev.id))
}

/// Pares (campo, valor) que un evento de catálogo escribe en un producto.
fn field_writes(ev: &Event) -> Vec<(String, Value)> {
    let p = &ev.payload;
    match ev.kind.as_str() {
        "price.changed" => p
            .get("price_cents")
            .map(|v| vec![("price_cents".to_string(), v.clone())])
            .unwrap_or_default(),
        "product.updated" => object_pairs(p.get("fields")),
        "product.upsert" => object_pairs(p.get("product")),
        _ => Vec::new(),
    }
}

fn object_pairs(obj: Option<&Value>) -> Vec<(String, Value)> {
    obj.and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter(|(k, _)| !NON_FIELDS.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn product_id_of(ev: &Event) -> Option<String> {
    let p = &ev.payload;
    p.get("product_id")
        .or_else(|| p.get("product").and_then(|x| x.get("id")))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn stock_delta(ev: &Event) -> i64 {
    let p = &ev.payload;
    match ev.kind.as_str() {
        "stock.counted" => {
            let counted = p.get("counted_milli").and_then(Value::as_i64).unwrap_or(0);
            let prev = p.get("previous_milli").and_then(Value::as_i64).unwrap_or(0);
            counted - prev
        }
        _ => p.get("delta_milli").and_then(Value::as_i64).unwrap_or(0),
    }
}

#[derive(Default)]
struct Fold {
    fields: HashMap<String, BTreeMap<String, Value>>,
    names: HashMap<String, String>,
    /// (producto, campo) → (valor anterior al primer cambio elegido, eventos).
    before: BTreeMap<(String, String), (Value, Vec<String>)>,
    unknown: BTreeSet<(String, String)>,
    stock: BTreeMap<String, (i64, Vec<String>)>,
}

impl Fold {
    fn apply(&mut self, ev: &Event, selected: bool) {
        if let Some(pid) = product_id_of(ev) {
            for (field, value) in field_writes(ev) {
                self.write_field(&pid, field, value, ev, selected);
            }
            if selected && matches!(ev.kind.as_str(), "stock.adjusted" | "stock.counted") {
                let entry = self.stock.entry(pid).or_default();
                entry.0 += stock_delta(ev);
                entry.1.push(ev.id.clone());
            }
        }
    }

    fn write_field(&mut self, pid: &str, field: String, value: Value, ev: &Event, selected: bool) {
        let state = self.fields.entry(pid.to_string()).or_default();
        let prev = state.get(&field).cloned();
        if selected && prev.as_ref() != Some(&value) {
            let key = (pid.to_string(), field.clone());
            match prev {
                // Sin valor anterior (alta): no se puede restaurar ese campo.
                _ if self.unknown.contains(&key) => {}
                Some(old) => {
                    let slot = self.before.entry(key).or_insert((old, Vec::new()));
                    slot.1.push(ev.id.clone());
                }
                None => {
                    self.unknown.insert(key);
                }
            }
        }
        if field == "name" {
            if let Some(n) = value.as_str() {
                self.names.insert(pid.to_string(), n.to_string());
            }
        }
        state.insert(field, value);
    }
}

/// Vista previa: qué quedaría tras revertir los cambios elegidos (R63).
pub fn preview_revert(store: &Store, filter: &RevertFilter) -> Result<RevertPlan> {
    validate_filter(filter)?;
    let events = store.all_events()?;
    validate_explicit_ids(&events, filter)?;
    let reverted = already_reverted(&events);

    let mut fold = Fold::default();
    for ev in &events {
        let selected =
            matches_filter(ev, filter) && !is_compensation(ev) && !reverted.contains(&ev.id);
        fold.apply(ev, selected);
    }

    let mut plan = RevertPlan::default();
    push_field_changes(&fold, &mut plan);
    push_stock_changes(store, &fold, &mut plan)?;
    Ok(plan)
}

fn display_name(fold: &Fold, pid: &str) -> String {
    fold.names
        .get(pid)
        .cloned()
        .unwrap_or_else(|| pid.to_string())
}

fn push_field_changes(fold: &Fold, plan: &mut RevertPlan) {
    for ((pid, field), (old, sources)) in &fold.before {
        let current = fold
            .fields
            .get(pid)
            .and_then(|f| f.get(field))
            .cloned()
            .unwrap_or(Value::Null);
        if &current == old {
            continue;
        }
        plan.changes.push(RevertChange {
            kind: if field == "price_cents" {
                "price"
            } else {
                "field"
            }
            .to_string(),
            product_id: pid.clone(),
            product_name: display_name(fold, pid),
            field: field.clone(),
            current,
            restored: old.clone(),
            source_event_ids: sources.clone(),
        });
    }
    for (pid, field) in &fold.unknown {
        plan.skipped.push(format!(
            "{}: '{field}' no tenía valor anterior (alta del producto).",
            display_name(fold, pid)
        ));
    }
}

fn push_stock_changes(store: &Store, fold: &Fold, plan: &mut RevertPlan) -> Result<()> {
    for (pid, (sum, sources)) in &fold.stock {
        if *sum == 0 {
            continue;
        }
        let current = get_current_stock(&store.conn, pid)?;
        plan.changes.push(RevertChange {
            kind: "stock".to_string(),
            product_id: pid.clone(),
            product_name: display_name(fold, pid),
            field: "stock_milli".to_string(),
            current: Value::from(current),
            restored: Value::from(current - sum),
            source_event_ids: sources.clone(),
        });
    }
    Ok(())
}

/// "Ver cómo estaba": reconstruye en memoria los eventos hasta `until_ms` (solo lectura).
pub fn state_at(store: &Store, until_ms: i64) -> Result<Vec<SnapshotProduct>> {
    let mut per_device: BTreeMap<String, Vec<Event>> = BTreeMap::new();
    for ev in store.all_events()? {
        per_device.entry(ev.device_id.clone()).or_default().push(ev);
    }
    // Prefijo por equipo: conserva la cadena de hashes de cada log.
    let mut prefix = Vec::new();
    for (_, mut evs) in per_device {
        evs.sort_by_key(|e| e.seq);
        prefix.extend(evs.into_iter().take_while(|e| e.created_at <= until_ms));
    }

    let mut mem = Store::open_memory("vista-pasado")?;
    mem.import(&prefix)?;

    let mut stmt = mem
        .conn
        .prepare("SELECT id, name, price_cents, active FROM products ORDER BY name, id")?;
    let rows = stmt.query_map(params![], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, price_cents, active) = row?;
        let stock_milli = get_current_stock(&mem.conn, &id)?;
        out.push(SnapshotProduct {
            id,
            name,
            price_cents,
            stock_milli,
            active: active != 0,
        });
    }
    Ok(out)
}
