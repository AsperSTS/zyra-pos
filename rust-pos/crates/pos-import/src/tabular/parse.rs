//! Interpretación de montos, cantidades y encabezados de columnas (T7.8).

use std::collections::BTreeMap;

use pos_core::text::search_key;

/// Importe en centavos desde texto como `$1,234.50`, `12,5` o `1.234,50`. Negativos no valen.
pub fn parse_money(text: &str) -> Option<i64> {
    parse_decimal(text, 2)
}

/// Cantidad en milésimas desde texto como `3`, `2.5` o `1,250`.
pub fn parse_qty_milli(text: &str) -> Option<i64> {
    parse_decimal(text, 3)
}

/// Decimal con `places` lugares, redondeo mitad arriba. El separador decimal es el último
/// símbolo `.`/`,`, salvo una sola coma seguida de exactamente 3 dígitos con 1–3 dígitos
/// delante (`1,234`): ahí es separador de miles. El punto siempre es decimal (uso en México).
fn parse_decimal(text: &str, places: usize) -> Option<i64> {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '$' | '\u{a0}'))
        .collect();
    if cleaned.is_empty() || cleaned.starts_with('-') {
        return None;
    }
    let last = cleaned.rfind(['.', ',']);
    let (whole, frac) = match last {
        Some(i) => {
            let (head, tail) = (cleaned.get(..i)?, cleaned.get(i + 1..)?);
            let single = cleaned.matches(['.', ',']).count() == 1;
            let thousands = cleaned.get(i..=i) == Some(",")
                && tail.len() == 3
                && places < 3
                && (1..=3).contains(&head.len())
                && !head.starts_with('0');
            if single && thousands {
                (format!("{head}{tail}"), String::new())
            } else {
                (head.to_string(), tail.to_string())
            }
        }
        None => (cleaned.clone(), String::new()),
    };
    let whole: String = whole.chars().filter(|c| !matches!(c, '.' | ',')).collect();
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let scale = 10i64.checked_pow(u32::try_from(places).ok()?)?;
    let whole_n: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let mut digits: Vec<i64> = frac
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(i64::from)
        .collect();
    let round_up = digits.get(places).is_some_and(|d| *d >= 5);
    digits.truncate(places);
    digits.resize(places, 0);
    let frac_n = digits.iter().fold(0i64, |acc, d| acc * 10 + d);
    whole_n
        .checked_mul(scale)?
        .checked_add(frac_n)?
        .checked_add(i64::from(round_up))
}

/// Sinónimos conocidos por campo, ya sin acentos y en mayúsculas.
fn synonyms(field: &str) -> &'static [&'static str] {
    match field {
        "name" => &[
            "NOMBRE",
            "PRODUCTO",
            "DESCRIPCION",
            "ARTICULO",
            "CLIENTE",
            "NAME",
        ],
        "price" => &["PRECIO", "PRECIO VENTA", "PRECIO DE VENTA", "PVP", "PRICE"],
        "cost" => &["COSTO", "PRECIO COSTO", "COSTO UNITARIO", "COST"],
        "barcode" => &[
            "CODIGO DE BARRAS",
            "CODIGO BARRAS",
            "BARCODE",
            "CODIGO",
            "EAN",
            "SKU",
        ],
        "internal_code" => &["CODIGO INTERNO", "CLAVE", "REFERENCIA"],
        "category" => &["CATEGORIA", "DEPARTAMENTO", "LINEA", "CATEGORY"],
        "stock" => &[
            "EXISTENCIA",
            "STOCK",
            "INVENTARIO",
            "CANTIDAD",
            "EXISTENCIAS",
        ],
        "min_stock" => &["MINIMO", "STOCK MINIMO", "INVENTARIO MINIMO"],
        "unit" => &["UNIDAD", "UNIDAD DE MEDIDA", "UNIT"],
        "phone" => &["TELEFONO", "CELULAR", "TEL", "PHONE", "WHATSAPP"],
        "note" => &["NOTA", "NOTAS", "COMENTARIO", "OBSERVACIONES"],
        _ => &[],
    }
}

/// Propone qué columna corresponde a cada campo, sin repetir columnas.
pub fn suggest_mapping(fields: &[&str], headers: &[String]) -> BTreeMap<String, usize> {
    let keys: Vec<String> = headers.iter().map(|h| search_key(h)).collect();
    let mut taken = vec![false; keys.len()];
    let mut out = BTreeMap::new();
    for field in fields {
        for syn in synonyms(field) {
            let found = keys
                .iter()
                .enumerate()
                .find(|(i, k)| !taken.get(*i).copied().unwrap_or(true) && k.as_str() == *syn);
            if let Some((i, _)) = found {
                if let Some(t) = taken.get_mut(i) {
                    *t = true;
                }
                out.insert((*field).to_string(), i);
                break;
            }
        }
    }
    out
}
