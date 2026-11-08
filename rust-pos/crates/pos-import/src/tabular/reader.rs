//! Lectura de CSV y XLSX a una tabla de texto (T7.8). Sin interpretar columnas todavía.

use std::io::Cursor;

use calamine::{Reader, Xlsx};

const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_ROWS: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// Lee según la extensión: `.csv`, `.txt`, `.tsv` o `.xlsx`. Los `.xls` viejos no se aceptan.
pub fn read_table(bytes: &[u8], file_name: &str) -> Result<Table, String> {
    if bytes.len() > MAX_BYTES {
        return Err("El archivo pesa más de 20 MB.".into());
    }
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut rows = match ext.as_str() {
        "csv" | "txt" | "tsv" => read_csv(bytes)?,
        "xlsx" => read_xlsx(bytes)?,
        "xls" | "xlsb" => {
            return Err("Guarda el archivo como .xlsx o CSV e inténtalo de nuevo.".into())
        }
        _ => return Err("Formato no compatible: usa CSV o XLSX.".into()),
    };
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    if rows.is_empty() {
        return Err("El archivo no tiene datos.".into());
    }
    if rows.len() > MAX_ROWS + 1 {
        return Err(format!("El archivo tiene más de {MAX_ROWS} renglones."));
    }
    let headers = rows.remove(0);
    Ok(Table { headers, rows })
}

/// UTF-8 (con o sin BOM); si no lo es, se asume Latin-1 / Windows-1252 básico.
fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    }
}

fn detect_delimiter(text: &str) -> u8 {
    let first = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    [b',', b';', b'\t', b'|']
        .into_iter()
        .max_by_key(|d| first.bytes().filter(|b| b == d).count())
        .unwrap_or(b',')
}

fn read_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let text = decode(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(detect_delimiter(&text))
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| format!("CSV mal formado: {e}"))?;
        rows.push(record.iter().map(|c| c.trim().to_string()).collect());
    }
    Ok(rows)
}

fn read_xlsx(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let mut book: Xlsx<_> =
        Xlsx::new(Cursor::new(bytes)).map_err(|e| format!("No se pudo abrir el Excel: {e}"))?;
    let name = book
        .sheet_names()
        .first()
        .cloned()
        .ok_or("El Excel no tiene hojas.")?;
    let range = book
        .worksheet_range(&name)
        .map_err(|e| format!("No se pudo leer la hoja: {e}"))?;
    Ok(range
        .rows()
        .map(|row| {
            row.iter()
                .map(|c| c.to_string().trim().to_string())
                .collect()
        })
        .collect())
}
