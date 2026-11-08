//! Sonda de sincronización: valida el camino real por HTTP contra una app viva.
//!
//! Uso:
//!   probe sell <dir> <n>        crea una venta de n piezas en <dir>
//!   probe hash <dir>            imprime la huella del estado
//!   probe sync <dir> <url>      intercambia eventos con <url> (como el botón)
//!
//! No toca ninguna base de datos en uso: ábrela solo cuando la app que la usa
//! esté cerrada, o usa una carpeta aparte.

use std::path::PathBuf;
use std::time::Duration;

use pos_core::ops::{add_stock, create_sale, SaleInput, SaleItemInput};
use pos_core::queries;
use pos_core::store::Store;
use pos_core::Event;
use serde_json::{json, Value};

fn main() {
    // nosemgrep: rust.lang.security.args.args
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("sell") => sell(&args),
        Some("hash") => hash(&args),
        Some("sync") => sync(&args),
        _ => Err("uso: probe sell|hash|sync <dir> [n|url]".to_string()),
    };

    match result {
        Ok(value) => println!("{}", serde_json::to_string_pretty(&value).unwrap()),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}

fn open(args: &[String]) -> Result<Store, String> {
    let dir = args
        .get(2)
        .ok_or_else(|| "falta la carpeta de datos".to_string())?;
    let path = PathBuf::from(dir);
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Store::open(path.join("pos.db"), "Sonda").map_err(|e| e.to_string())
}

fn sell(args: &[String]) -> Result<Value, String> {
    let count = args
        .get(3)
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(1);
    let mut store = open(args)?;
    pos_core::seed::seed_demo(&mut store).map_err(|e| e.to_string())?;

    let products = queries::list_products(&store.conn, "", false, 5).map_err(|e| e.to_string())?;
    let product = products
        .first()
        .ok_or_else(|| "no hay productos".to_string())?;
    let product_id = product["id"].as_str().unwrap().to_string();

    let actor = pos_core::Actor::system();
    let stock = product["stock_milli"].as_i64().unwrap_or(0);
    if stock < count * 1000 {
        add_stock(
            &actor,
            &mut store,
            &product_id,
            (count * 1000) - stock + 5000,
            "ajuste",
            "sonda",
        )
        .map_err(|e| e.to_string())?;
    }

    let price = product["price_cents"].as_i64().unwrap_or(0);
    let sale = create_sale(
        &actor,
        &mut store,
        SaleInput {
            items: vec![SaleItemInput {
                product_id: Some(product_id),
                code: None,
                name: None,
                qty_milli: count * 1000,
                unit_price_cents: price,
                discount_cents: None,

                price_override_reason: None,
            }],
            payment_method: "efectivo".to_string(),
            paid_cents: price * count,
            payments: None,
            customer_id: None,
            discount_cents: 0,
            note: "venta de la sonda".to_string(),
        },
    )
    .map_err(|e| e.to_string())?;

    Ok(json!({
        "sale": sale,
        "events": store.event_count().map_err(|e| e.to_string())?,
        "hash": store.state_hash().map_err(|e| e.to_string())?,
    }))
}

fn hash(args: &[String]) -> Result<Value, String> {
    let store = open(args)?;
    Ok(json!({
        "device": store.device_id,
        "events": store.event_count().map_err(|e| e.to_string())?,
        "hash": store.state_hash().map_err(|e| e.to_string())?,
        "heads": store.heads().map_err(|e| e.to_string())?,
    }))
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())
}

fn sync(args: &[String]) -> Result<Value, String> {
    let base = args
        .get(3)
        .ok_or_else(|| "falta la url".to_string())?
        .trim_end_matches('/')
        .to_string();
    let mut store = open(args)?;
    let client = client()?;

    let hello: Value = client
        .get(format!("{base}/hello"))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    let remote_hash_before = hello["state_hash"].as_str().unwrap_or("").to_string();
    let mut received = 0usize;

    if let Some(heads) = hello["heads"].as_array() {
        for head in heads {
            let device = head["device_id"].as_str().unwrap_or("").to_string();
            if device.is_empty() {
                continue;
            }
            let remote_seq = head["seq"].as_i64().unwrap_or(0);
            let local_seq = store.max_seq_for(&device).map_err(|e| e.to_string())?;
            if remote_seq > local_seq {
                let url = format!("{base}/events?device={device}&after={local_seq}&limit=5000");
                let events: Vec<Event> = client
                    .get(url)
                    .send()
                    .and_then(|r| r.error_for_status())
                    .map_err(|e| e.to_string())?
                    .json()
                    .map_err(|e| e.to_string())?;
                received += store.import(&events).map_err(|e| e.to_string())?;
            }
        }
    }

    let our_id = store.device_id.clone();
    let peer_seq = hello["heads"]
        .as_array()
        .and_then(|heads| {
            heads
                .iter()
                .find(|h| h["device_id"].as_str() == Some(our_id.as_str()))
                .and_then(|h| h["seq"].as_i64())
        })
        .unwrap_or(0);
    let events = store
        .export_since(Some(&our_id), peer_seq, 5000)
        .map_err(|e| e.to_string())?;
    let mut sent = 0i64;
    if !events.is_empty() {
        let response: Value = client
            .post(format!("{base}/events"))
            .json(&events)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .map_err(|e| e.to_string())?;
        sent = response["accepted"].as_i64().unwrap_or(0);
    }

    let after: Value = client
        .get(format!("{base}/hello"))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    let local_hash = store.state_hash().map_err(|e| e.to_string())?;
    let remote_hash = after["state_hash"].as_str().unwrap_or("").to_string();

    Ok(json!({
        "received": received,
        "sent": sent,
        "local_hash": local_hash,
        "remote_hash_before": remote_hash_before,
        "remote_hash": remote_hash,
        "converged": local_hash == remote_hash,
        "events_local": store.event_count().map_err(|e| e.to_string())?,
        "remote": after,
    }))
}
