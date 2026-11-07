//! Conversiones exactas y clasificación de movimientos de Eleventa.
//! Port de las funciones puras de `zyra/migration/eleventa/direct.py`.
//! El dinero y las cantidades nunca pasan por coma flotante, salvo los FLOAT de 32 bits
//! de Firebird, que se redondean a 6 decimales antes de convertirse.

use pos_core::text::search_key;

use crate::fdb::Timestamp;

/// Resultado de una conversión: el entero y si hubo que redondear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rounded {
    pub value: i64,
    pub rounded: bool,
}

/// Multiplica `mantissa * 10^exp` (exp puede ser negativo) con redondeo comercial
/// (mitad lejos de cero). Devuelve `None` si el resultado no cabe en i64.
fn scaled(mantissa: i128, exp: i32) -> Option<Rounded> {
    if exp >= 0 {
        let factor = 10i128.checked_pow(u32::try_from(exp).ok()?)?;
        let value = mantissa.checked_mul(factor)?;
        return Some(Rounded {
            value: i64::try_from(value).ok()?,
            rounded: false,
        });
    }
    let divisor = 10i128.checked_pow(u32::try_from(-exp).ok()?)?;
    let mut q = mantissa / divisor;
    let r = mantissa % divisor;
    if r != 0 && r.abs() * 2 >= divisor {
        q += mantissa.signum();
    }
    Some(Rounded {
        value: i64::try_from(q).ok()?,
        rounded: r != 0,
    })
}

/// Pesos (`mantissa * 10^scale`, como sale del FDB) a centavos. Redondeo comercial.
pub fn to_cents(mantissa: i64, scale: i8) -> Option<Rounded> {
    scaled(i128::from(mantissa), i32::from(scale) + 2)
}

/// Cantidad (`mantissa * 10^scale`) a milésimas. Redondeo comercial.
pub fn to_milli(mantissa: i64, scale: i8) -> Option<Rounded> {
    scaled(i128::from(mantissa), i32::from(scale) + 3)
}

/// Cantidad FLOAT de 32 bits a milésimas. Se redondea a 6 decimales antes de convertir,
/// igual que `round(float(v), 6)` en Zyra (0.1 de un FLOAT trae ruido en el último bit).
pub fn float_to_milli(value: f64) -> Option<Rounded> {
    if !value.is_finite() {
        return None;
    }
    let text = format!("{value:.6}");
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.as_str()),
    };
    let joined: String = digits.chars().filter(|c| *c != '.').collect();
    let mantissa: i128 = joined.parse().ok()?;
    let signed = if negative { -mantissa } else { mantissa };
    scaled(signed, 3 - 6)
}

/// Motivo de un ajuste de inventario, de una lista corta, a partir del texto libre que se tecleó.
pub fn reason_of(description: &str) -> &'static str {
    let text = search_key(description).to_lowercase();
    if text.starts_with("ajuste de inventario") {
        return "cantidad";
    }
    let text = match text.split_once(':') {
        Some((_, after)) => after.to_string(),
        None => text,
    };
    let qty = ["cant", "catid", "existen", "no hay", "agot", "ya no"]
        .iter()
        .any(|k| text.contains(k));
    let price = text.contains("precio");
    if price && qty {
        return "precio_y_cantidad";
    }
    if price {
        return "precio";
    }
    if text.contains("costo") {
        return "costo";
    }
    if qty {
        return "cantidad";
    }
    "otro"
}

/// Tipo de movimiento en Zyra (`None` = venta, que no es un movimiento) y el signo de CANTIDAD en Eleventa.
/// Ventas y devoluciones restan la cantidad que traen; el resto la suman.
pub fn classify_movement(description: &str) -> (Option<&'static str>, i8) {
    let d = description.trim().to_lowercase();
    if d.starts_with("venta") {
        return (None, -1);
    }
    if d.starts_with("devol") {
        return (Some("devolucion"), -1);
    }
    if d.starts_with("alta inicial") {
        return (Some("inicial"), 1);
    }
    if d.starts_with("recep") {
        return (Some("compra"), 1);
    }
    (Some("ajuste"), 1)
}

/// Fecha y hora al formato que lee SQLAlchemy: `YYYY-MM-DD HH:MM:SS[.ffffff]`.
pub fn stamp(ts: &Timestamp) -> String {
    let d = ts.date;
    let t = ts.time;
    let mut out = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        d.year, d.month, d.day, t.hour, t.minute, t.second
    );
    if t.micros != 0 {
        out.push_str(&format!(".{:06}", t.micros));
    }
    out
}

/// Días civiles desde 1970-01-01 (algoritmo de Howard Hinnant).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Convierte un `Timestamp` de Firebird a milisegundos desde la época Unix (UTC).
pub fn timestamp_ms(ts: &Timestamp) -> i64 {
    let days = days_from_civil(ts.date.year, ts.date.month, ts.date.day);
    days * 86_400_000
        + ts.time.hour as i64 * 3_600_000
        + ts.time.minute as i64 * 60_000
        + ts.time.second as i64 * 1_000
        + ts.time.micros as i64 / 1_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fdb::{Date, Time};

    fn r(value: i64, rounded: bool) -> Option<Rounded> {
        Some(Rounded { value, rounded })
    }

    #[test]
    fn pesos_a_centavos_exacto() {
        assert_eq!(to_cents(1_650_000, -4), r(16_500, false)); // 165.0000
        assert_eq!(to_cents(35, -3), r(4, true)); // 0.035: 3.5 centavos suben
        assert_eq!(to_cents(34, -3), r(3, true)); // 0.034
        assert_eq!(to_cents(1250, -2), r(1250, false)); // 12.50
        assert_eq!(to_cents(-5, -3), r(-1, true)); // -0.005 redondea lejos de cero
        assert_eq!(to_cents(0, 0), r(0, false));
    }

    #[test]
    fn centavos_no_usa_coma_flotante() {
        assert_eq!(to_cents(115, -2), r(115, false)); // 1.15 * 100 en float daría 114.99999999999999
    }

    #[test]
    fn cantidades_a_milesimas() {
        assert_eq!(float_to_milli(1.0), r(1000, false));
        assert_eq!(float_to_milli(2.5), r(2500, false));
        assert_eq!(float_to_milli(0.1), r(100, false));
        assert_eq!(float_to_milli(9.999_999_747_378_752e-5), r(0, true));
        assert_eq!(float_to_milli(f64::NAN), None);
        assert_eq!(to_milli(1, 0), r(1000, false));
    }

    #[test]
    fn motivos_de_ajuste_escritos_a_mano_caen_en_la_lista() {
        let casos = [
            ("Ajuste: precio", "precio"),
            ("Ajuste: CAMBIO DE PRECIO", "precio"),
            ("Ajuste: precio del costo", "precio"),
            ("Ajuste: cantidad", "cantidad"),
            ("Ajuste: CATIDAD", "cantidad"),
            ("Ajuste: cantiddad existente", "cantidad"),
            ("Ajuste: ya no hay", "cantidad"),
            ("Ajuste: precio y cantidad ", "precio_y_cantidad"),
            ("Ajuste: motivo precio y agotado", "precio_y_cantidad"),
            ("Ajuste: costo", "costo"),
            ("Ajuste de inventario #7", "cantidad"),
            ("Ajuste: Axel", "otro"),
        ];
        for (texto, motivo) in casos {
            assert_eq!(reason_of(texto), motivo, "{texto}");
        }
    }

    #[test]
    fn signo_de_los_movimientos_de_eleventa() {
        assert_eq!(classify_movement("Venta #12"), (None, -1));
        assert_eq!(
            classify_movement("Devolución de venta #12"),
            (Some("devolucion"), -1)
        );
        assert_eq!(
            classify_movement("Alta inicial de producto"),
            (Some("inicial"), 1)
        );
        assert_eq!(
            classify_movement("Recepción de inventario #4"),
            (Some("compra"), 1)
        );
        assert_eq!(classify_movement("Ajuste: precio"), (Some("ajuste"), 1));
    }

    #[test]
    fn fecha_en_el_formato_de_sqlalchemy() {
        let sin_micros = Timestamp {
            date: Date {
                year: 2023,
                month: 4,
                day: 6,
            },
            time: Time {
                hour: 13,
                minute: 17,
                second: 22,
                micros: 0,
            },
        };
        assert_eq!(stamp(&sin_micros), "2023-04-06 13:17:22");
        let con_micros = Timestamp {
            date: Date {
                year: 2023,
                month: 4,
                day: 6,
            },
            time: Time {
                hour: 12,
                minute: 41,
                second: 15,
                micros: 164_000,
            },
        };
        assert_eq!(stamp(&con_micros), "2023-04-06 12:41:15.164000");
    }

    #[test]
    fn fecha_a_milisegundos_unix() {
        let ts = Timestamp {
            date: Date {
                year: 1970,
                month: 1,
                day: 1,
            },
            time: Time {
                hour: 0,
                minute: 0,
                second: 0,
                micros: 0,
            },
        };
        assert_eq!(timestamp_ms(&ts), 0);

        let ts2 = Timestamp {
            date: Date {
                year: 2023,
                month: 4,
                day: 6,
            },
            time: Time {
                hour: 13,
                minute: 17,
                second: 22,
                micros: 0,
            },
        };
        assert_eq!(timestamp_ms(&ts2), 1_680_787_042_000);
    }
}
