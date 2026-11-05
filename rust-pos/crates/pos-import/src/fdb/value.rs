//! Tipos de columna de Firebird 2.x y decodificación de valores.

use super::bytes::{i32_at, i64_at, sub, u16_at, u32_at, u8_at};
use super::{FdbError, FdbFile};

/// Días entre 1858-11-17 (día 0 de Firebird) y 1970-01-01.
const DAYS_TO_UNIX_EPOCH: i64 = 40_587;

pub(crate) const DT_TEXT: u8 = 1;
pub(crate) const DT_VARYING: u8 = 3;
pub(crate) const DT_SHORT: u8 = 8;
pub(crate) const DT_LONG: u8 = 9;
pub(crate) const DT_REAL: u8 = 11;
pub(crate) const DT_DOUBLE: u8 = 12;
pub(crate) const DT_DATE: u8 = 14;
pub(crate) const DT_TIME: u8 = 15;
pub(crate) const DT_TIMESTAMP: u8 = 16;
pub(crate) const DT_BLOB: u8 = 17;
pub(crate) const DT_INT64: u8 = 19;

/// Descriptor de una columna dentro de un formato de registro (12 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Desc {
    pub dtype: u8,
    pub scale: i8,
    pub length: u16,
    pub sub_type: i16,
    pub offset: usize,
}

impl Desc {
    pub(crate) const SIZE: usize = 12;

    pub(crate) fn parse(b: &[u8], o: usize) -> Result<Self, FdbError> {
        Ok(Self {
            dtype: u8_at(b, o)?,
            scale: u8_at(b, o + 1)? as i8,
            length: u16_at(b, o + 2)?,
            sub_type: u16_at(b, o + 4)? as i16,
            offset: u32_at(b, o + 8)? as usize,
        })
    }

    pub(crate) fn type_name(&self) -> String {
        let name = match self.dtype {
            DT_TEXT => "CHAR",
            DT_VARYING => "VARCHAR",
            DT_SHORT => "SMALLINT",
            DT_LONG => "INTEGER",
            DT_INT64 => "BIGINT",
            DT_REAL => "FLOAT",
            DT_DOUBLE => "DOUBLE",
            DT_DATE => "DATE",
            DT_TIME => "TIME",
            DT_TIMESTAMP => "TIMESTAMP",
            DT_BLOB => "BLOB",
            other => return format!("DTYPE({other})"),
        };
        name.to_string()
    }

    /// Longitud mínima en bytes que exige cada tipo (0 si no se verifica).
    fn min_length(&self) -> usize {
        match self.dtype {
            DT_VARYING | DT_SHORT => 2,
            DT_LONG | DT_REAL | DT_DATE | DT_TIME => 4,
            DT_INT64 | DT_DOUBLE | DT_TIMESTAMP | DT_BLOB => 8,
            _ => 0,
        }
    }
}

/// Valor decodificado de una celda. El dinero viaja como `Decimal` exacto.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    /// `mantissa * 10^scale`, sin pérdida. Ej.: 1650000 con escala -4 = 165.0000.
    Decimal {
        mantissa: i64,
        scale: i8,
    },
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
    Date(Date),
    Time(Time),
    Timestamp(Timestamp),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// Microsegundos.
    pub micros: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timestamp {
    pub date: Date,
    pub time: Time,
}

/// Bytes CP1252 a texto. Eleventa escribe en CP1252 aunque la base diga `CHARACTER SET NONE`.
/// Los cinco códigos sin carácter asignado (0x81, 0x8D, 0x8F, 0x90, 0x9D) se conservan como control C1.
pub fn decode_text(raw: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    raw.iter()
        .map(|&c| match c {
            0x80..=0x9F => HIGH
                .get(usize::from(c - 0x80))
                .copied()
                .unwrap_or('\u{FFFD}'),
            _ => char::from(c),
        })
        .collect()
}

/// Nombre de identificador: ASCII imprimible con relleno de espacios o ceros.
/// Un nombre con bytes fuera de ASCII imprimible se devuelve vacío (no es una fila válida).
pub(crate) fn name(raw: &[u8]) -> String {
    let mut end = raw.len();
    while end > 0 && matches!(raw.get(end - 1), Some(b' ') | Some(0)) {
        end -= 1;
    }
    let trimmed = raw.get(..end).unwrap_or(&[]);
    if trimmed.iter().any(|&c| !(0x20..=0x7E).contains(&c)) {
        return String::new();
    }
    String::from_utf8(trimmed.to_vec()).unwrap_or_default()
}

/// Días desde 1858-11-17 a fecha civil (algoritmo de calendario gregoriano proléptico).
pub(crate) fn date_from_firebird_days(days: i32) -> Date {
    let z = i64::from(days) - DAYS_TO_UNIX_EPOCH + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Date {
        year,
        month: month as u32,
        day: day as u32,
    }
}

/// Unidades de 1/10 000 s desde la medianoche a hora.
pub(crate) fn time_from_units(units: u32) -> Result<Time, FdbError> {
    let seconds = units / 10_000;
    let frac = units % 10_000;
    if seconds >= 86_400 {
        return Err(FdbError::new(format!("hora fuera de rango ({units})")));
    }
    Ok(Time {
        hour: seconds / 3600,
        minute: seconds / 60 % 60,
        second: seconds % 60,
        micros: frac * 100,
    })
}

impl FdbFile {
    /// Decodifica una celda de `rec` según su descriptor. Falla si la celda no cabe o no se entiende.
    pub(crate) fn decode_value(&self, rec: &[u8], f: &Desc) -> Result<Value, FdbError> {
        if f.dtype == DT_BLOB {
            let b = sub(rec, f.offset, usize::from(f.length))?;
            return self.decode_blob(b, f);
        }
        decode_plain(rec, f)
    }

    fn decode_blob(&self, b: &[u8], f: &Desc) -> Result<Value, FdbError> {
        if u32_at(b, 0)? == 0 && u32_at(b, 4)? == 0 {
            return Ok(Value::Null);
        }
        let data = self.read_blob(b)?;
        if f.sub_type == 1 {
            return Ok(Value::Text(decode_text(&data)));
        }
        Ok(match String::from_utf8(data) {
            Ok(text) => Value::Text(text),
            Err(exc) => Value::Bytes(exc.into_bytes()),
        })
    }
}

/// Tipos que no necesitan el archivo (todo menos BLOB).
pub(crate) fn decode_plain(rec: &[u8], f: &Desc) -> Result<Value, FdbError> {
    let b = sub(rec, f.offset, usize::from(f.length))?;
    if b.len() < f.min_length() {
        return Err(FdbError::new(format!(
            "columna de {} bytes es menor que el tipo {}",
            b.len(),
            f.dtype
        )));
    }
    match f.dtype {
        DT_SHORT | DT_LONG | DT_INT64 => decode_integer(b, f),
        DT_TEXT => Ok(Value::Text(
            decode_text(b).trim_end_matches(' ').to_string(),
        )),
        DT_VARYING => {
            let n = usize::from(u16_at(b, 0)?);
            Ok(Value::Text(decode_text(sub(b, 2, n)?)))
        }
        DT_REAL => Ok(Value::Float(f64::from(f32::from_bits(u32_at(b, 0)?)))),
        DT_DOUBLE => Ok(Value::Float(f64::from_bits(i64_at(b, 0)? as u64))),
        DT_DATE => Ok(Value::Date(date_from_firebird_days(i32_at(b, 0)?))),
        DT_TIME => Ok(Value::Time(time_from_units(u32_at(b, 0)?)?)),
        DT_TIMESTAMP => Ok(Value::Timestamp(Timestamp {
            date: date_from_firebird_days(i32_at(b, 0)?),
            time: time_from_units(u32_at(b, 4)?)?,
        })),
        other => Err(FdbError::new(format!("tipo {other} no soportado"))),
    }
}

fn decode_integer(b: &[u8], f: &Desc) -> Result<Value, FdbError> {
    if f.scale > 0 || f.scale < -18 {
        return Err(FdbError::new(format!("escala {} no soportada", f.scale)));
    }
    let v = match f.dtype {
        DT_SHORT => i64::from(u16_at(b, 0)? as i16),
        DT_LONG => i64::from(u32_at(b, 0)? as i32),
        _ => i64_at(b, 0)?,
    };
    Ok(if f.scale == 0 {
        Value::Int(v)
    } else {
        Value::Decimal {
            mantissa: v,
            scale: f.scale,
        }
    })
}
