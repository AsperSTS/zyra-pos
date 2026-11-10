//! Módulo de impresión de tickets térmicos y control de cajón de dinero (T7.3).

use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use pos_core::auth::Actor;
use pos_core::dto::SaleDetail;
use pos_core::money::{Cents, Milli};
use pos_core::ops::settings::update_setting;
use pos_core::queries::sales::get_sale;
use pos_core::queries::settings::get_setting;
use pos_core::store::Store;
pub use pos_print::{
    build_open_drawer_escpos, build_receipt_escpos, build_test_ticket_escpos, PaperWidth,
    PrintOptions, PrinterResult, PrinterSettings, ReceiptData, ReceiptItem, ReceiptPayment,
};
use rusqlite::Connection;

pub const KEY_PRINTER_ENABLED: &str = "printer_enabled";
pub const KEY_PRINTER_TYPE: &str = "printer_type";
pub const KEY_PRINTER_IP: &str = "printer_ip";
pub const KEY_PRINTER_PORT: &str = "printer_port";
pub const KEY_PRINTER_WIDTH: &str = "printer_width";
pub const KEY_PRINTER_OPEN_DRAWER: &str = "printer_open_drawer";
pub const KEY_PRINTER_AUTO_PRINT: &str = "printer_auto_print";

/// Recupera la configuración actual de la impresora desde la base de datos.
pub fn get_printer_settings_from_db(conn: &Connection) -> PrinterSettings {
    let enabled = get_setting(conn, KEY_PRINTER_ENABLED)
        .ok()
        .flatten()
        .is_some_and(|v| v == "true" || v == "1");
    let connection_type = get_setting(conn, KEY_PRINTER_TYPE)
        .ok()
        .flatten()
        .unwrap_or_else(|| "none".to_string());
    let ip = get_setting(conn, KEY_PRINTER_IP)
        .ok()
        .flatten()
        .unwrap_or_default();
    let port = get_setting(conn, KEY_PRINTER_PORT)
        .ok()
        .flatten()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(9100);
    let paper_width = match get_setting(conn, KEY_PRINTER_WIDTH)
        .ok()
        .flatten()
        .as_deref()
    {
        Some("80mm") => PaperWidth::Width80mm,
        _ => PaperWidth::Width58mm,
    };
    let open_drawer_on_sale = get_setting(conn, KEY_PRINTER_OPEN_DRAWER)
        .ok()
        .flatten()
        .is_some_and(|v| v == "true" || v == "1");
    let auto_print_on_sale = get_setting(conn, KEY_PRINTER_AUTO_PRINT)
        .ok()
        .flatten()
        .is_some_and(|v| v == "true" || v == "1");

    PrinterSettings {
        enabled,
        connection_type,
        ip,
        port,
        paper_width,
        open_drawer_on_sale,
        auto_print_on_sale,
    }
}

/// Guarda la configuración de la impresora emitiendo eventos de ajuste.
pub fn save_printer_settings_in_db(
    actor: &Actor,
    store: &mut Store,
    cfg: &PrinterSettings,
) -> Result<(), String> {
    let pairs = [
        (
            KEY_PRINTER_ENABLED,
            if cfg.enabled { "true" } else { "false" },
        ),
        (KEY_PRINTER_TYPE, cfg.connection_type.as_str()),
        (KEY_PRINTER_IP, cfg.ip.as_str()),
        (KEY_PRINTER_PORT, &cfg.port.to_string()),
        (
            KEY_PRINTER_WIDTH,
            match cfg.paper_width {
                PaperWidth::Width58mm => "58mm",
                PaperWidth::Width80mm => "80mm",
            },
        ),
        (
            KEY_PRINTER_OPEN_DRAWER,
            if cfg.open_drawer_on_sale {
                "true"
            } else {
                "false"
            },
        ),
        (
            KEY_PRINTER_AUTO_PRINT,
            if cfg.auto_print_on_sale {
                "true"
            } else {
                "false"
            },
        ),
    ];

    for (k, v) in pairs {
        update_setting(actor, store, k, v).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Envía un bloque de bytes a una impresora térmica por TCP raw en puerto 9100.
pub fn send_tcp_printer(ip: &str, port: u16, data: &[u8], timeout_secs: u64) -> Result<(), String> {
    if ip.trim().is_empty() {
        return Err(
            "Falta la dirección de la impresora. Escríbala en Ajustes > Impresión.".to_string(),
        );
    }
    let addr_str = format!("{}:{}", ip.trim(), port);
    let socket_addr: SocketAddr = addr_str
        .to_socket_addrs()
        .map_err(|e| format!("Dirección de impresora inválida '{}': {}", addr_str, e))?
        .next()
        .ok_or_else(|| format!("No se pudo resolver la IP '{}'", ip))?;

    let timeout = Duration::from_secs(timeout_secs);
    let mut stream = TcpStream::connect_timeout(&socket_addr, timeout).map_err(|e| {
        format!(
            "No se pudo conectar a la impresora en {}:{}. Verifique que esté encendida y en la misma red. ({})",
            ip, port, e
        )
    })?;

    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| format!("Error configurando tiempo de espera: {}", e))?;

    stream
        .write_all(data)
        .map_err(|e| format!("Error enviando bytes de ticket: {}", e))?;

    stream
        .flush()
        .map_err(|e| format!("Error vaciando búfer a la impresora: {}", e))?;

    Ok(())
}

/// Convierte milisegundos Unix en texto de fecha y hora local básico `AAAA-MM-DD HH:MM`.
fn format_epoch_millis(millis: i64) -> String {
    let secs = (millis / 1000).max(0);
    let days = secs / 86400;
    let rem = secs % 86400;
    let hours = rem / 3600;
    let minutes = (rem % 3600) / 60;

    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, hours, minutes)
}

/// Obtiene el nombre del cliente si la venta está asociada a uno.
fn query_customer_name(conn: &Connection, customer_id: Option<&str>) -> Option<String> {
    customer_id.and_then(|cid| {
        conn.query_row("SELECT name FROM customers WHERE id = ?1", [cid], |r| {
            r.get(0)
        })
        .ok()
    })
}

/// Renglones del ticket: cantidad, precio unitario, promoción y subtotal de cada artículo.
fn receipt_items(sale: &SaleDetail) -> Vec<ReceiptItem> {
    sale.items
        .iter()
        .map(|it| ReceiptItem {
            name: it.name.clone(),
            qty: Milli(it.qty_milli).to_string(),
            unit_price: Some(Cents(it.unit_price_cents).to_string()),
            promo_or_discount: it.promo_name.clone(),
            subtotal: Cents(it.subtotal_cents).to_string(),
        })
        .collect()
}

/// Nombre de la forma de pago como se imprime.
fn payment_label(method: &str) -> &str {
    match method {
        "efectivo" => "Efectivo",
        "tarjeta" => "Tarjeta",
        "transferencia" => "Transferencia",
        "fiado" => "Crédito / Fiado",
        "mixto" => "Pago mixto",
        other => other,
    }
}

/// Carga los datos de la venta y genera el comprobante térmico listo para imprimir.
pub fn build_receipt_from_sale(
    conn: &Connection,
    sale_id: &str,
    opts: &PrintOptions,
) -> Result<(ReceiptData, Vec<u8>), String> {
    let sale_val = get_sale(conn, sale_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Venta '{}' no encontrada", sale_id))?;
    let sale: SaleDetail = serde_json::from_value(sale_val)
        .map_err(|e| format!("Error deserializando detalle de venta: {}", e))?;

    let store_name = get_setting(conn, "business_name")
        .ok()
        .flatten()
        .unwrap_or_else(|| "TIENDA DEMO".to_string());
    let footer_text = get_setting(conn, "receipt_footer")
        .ok()
        .flatten()
        .unwrap_or_else(|| "¡Gracias por su compra!".to_string());

    let customer_name = query_customer_name(conn, sale.customer_id.as_deref());

    let receipt_items = receipt_items(&sale);
    let payment_label = payment_label(&sale.payment_method);

    let receipt = ReceiptData {
        store_name,
        subtitle: Some("Punto de venta".to_string()),
        address: None,
        phone: None,
        folio: sale.folio.clone(),
        date_time: format_epoch_millis(sale.created_at),
        cashier: None,
        customer: customer_name,
        items: receipt_items,
        total: Cents(sale.total_cents).to_string(),
        payments: vec![ReceiptPayment {
            label: payment_label.to_string(),
            amount: Cents(sale.total_cents).to_string(),
        }],
        received_amount: if sale.paid_cents > 0 {
            Some(Cents(sale.paid_cents).to_string())
        } else {
            None
        },
        change_amount: if sale.change_cents > 0 {
            Some(Cents(sale.change_cents).to_string())
        } else {
            None
        },
        footer_lines: vec![footer_text],
        qr_payload: Some(sale.folio),
        is_cancelled: sale.status == "cancelada",
    };

    let bytes = build_receipt_escpos(&receipt, opts);
    Ok((receipt, bytes))
}

/// Envía un ticket de prueba a la impresora para comprobar configuración física y de red.
pub fn test_printer_connection(
    ip: &str,
    port: u16,
    paper_width: PaperWidth,
) -> Result<PrinterResult, String> {
    let opts = PrintOptions {
        paper_width,
        open_drawer: false,
        cut_paper: true,
        print_qr: true,
    };
    let bytes = build_test_ticket_escpos("TIENDA DEMO", &opts);
    send_tcp_printer(ip, port, &bytes, 4)?;

    Ok(PrinterResult {
        success: true,
        message: format!("Ticket de prueba enviado correctamente a {}:{}", ip, port),
    })
}

/// Envía el pulso para abrir el cajón de dinero conectado a la impresora.
pub fn open_cash_drawer_job(conn: &Connection) -> Result<PrinterResult, String> {
    let cfg = get_printer_settings_from_db(conn);
    send_open_drawer(&cfg)
}

/// Envía la señal de apertura de cajón con la configuración dada sin bloquear la BD.
pub fn send_open_drawer(cfg: &PrinterSettings) -> Result<PrinterResult, String> {
    if !cfg.enabled || cfg.connection_type != "network" {
        return Ok(PrinterResult {
            success: false,
            message: "La impresora térmica de red no está habilitada en Ajustes.".to_string(),
        });
    }

    let bytes = build_open_drawer_escpos();
    send_tcp_printer(&cfg.ip, cfg.port, &bytes, 3)?;

    Ok(PrinterResult {
        success: true,
        message: "Cajón de dinero abierto con éxito.".to_string(),
    })
}

/// Prepara los bytes del ticket leyendo la BD. Debe llamarse con la conexión activa.
pub fn prepare_sale_ticket(
    conn: &Connection,
    sale_id: &str,
) -> Result<Option<(PrinterSettings, Vec<u8>)>, String> {
    let cfg = get_printer_settings_from_db(conn);
    if !cfg.enabled || cfg.connection_type != "network" {
        return Ok(None);
    }

    let opts = PrintOptions {
        paper_width: cfg.paper_width,
        open_drawer: cfg.open_drawer_on_sale,
        cut_paper: true,
        print_qr: true,
    };

    let (_, bytes) = build_receipt_from_sale(conn, sale_id, &opts)?;
    Ok(Some((cfg, bytes)))
}

/// Envía el ticket preparado a la impresora térmica vía TCP sin mantener el lock de la BD.
pub fn send_prepared_ticket(
    prep: Option<(PrinterSettings, Vec<u8>)>,
) -> Result<PrinterResult, String> {
    let Some((cfg, bytes)) = prep else {
        return Ok(PrinterResult {
            success: false,
            message: "Impresora de red desactivada. Use compartir o imprimir en pantalla."
                .to_string(),
        });
    };

    send_tcp_printer(&cfg.ip, cfg.port, &bytes, 4)?;

    Ok(PrinterResult {
        success: true,
        message: "Ticket enviado a la impresora térmica.".to_string(),
    })
}

/// Ejecuta la impresión de una venta respetando la configuración activa.
pub fn print_sale_ticket_job(conn: &Connection, sale_id: &str) -> Result<PrinterResult, String> {
    let prep = prepare_sale_ticket(conn, sale_id)?;
    send_prepared_ticket(prep)
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_forma_de_pago_se_imprime_en_espanol_con_acento() {
        assert_eq!(super::payment_label("fiado"), "Crédito / Fiado");
        assert_eq!(super::payment_label("mixto"), "Pago mixto");
        assert_eq!(super::payment_label("vale"), "vale");
    }

    use super::*;

    #[test]
    fn sin_direccion_de_impresora_pide_escribirla_en_vez_de_conectar() {
        for ip in ["", "   "] {
            let err = send_tcp_printer(ip, 9100, b"x", 1).unwrap_err();
            assert!(
                err.contains("Falta la dirección"),
                "mensaje inesperado: {err}"
            );
        }
    }

    #[test]
    fn la_configuracion_nueva_no_trae_una_ip_inventada() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        assert_eq!(get_printer_settings_from_db(&conn).ip, "");
    }
}
