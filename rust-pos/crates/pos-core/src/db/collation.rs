//! Orden alfabético del español para SQLite.
//!
//! `COLLATE NOCASE` de SQLite compara bytes: "CAFÉ" quedaba después de "CAFETERA" y "PIÑATA"
//! después de "PIZZA". La colación `ES` ordena como un diccionario: ignora mayúsculas y acentos
//! y pone la ñ entre la n y la o ("PINZA" < "PIÑATA" < "PIZZA").

use std::cmp::Ordering;

use rusqlite::Connection;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Nombre de la colación en las consultas: `ORDER BY name COLLATE ES`.
pub const NAME: &str = "ES";

const TILDE: char = '\u{0303}';

/// Clave de orden: cada carácter se duplica para dejar un hueco entre la n y la o que ocupa la ñ.
fn key(text: &str) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::with_capacity(text.len());
    for c in text.to_lowercase().nfd() {
        if c == TILDE && out.last() == Some(&(u32::from('n') * 2)) {
            if let Some(last) = out.last_mut() {
                *last += 1; // ñ
            }
        } else if !is_combining_mark(c) {
            out.push(u32::from(c) * 2);
        }
    }
    out
}

/// Compara dos textos en orden de diccionario español; a igualdad, desempata por el texto original
/// para que el resultado sea siempre el mismo.
pub fn compare(a: &str, b: &str) -> Ordering {
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

/// Registra la colación `ES` en una conexión. Debe hacerse en cada conexión que consulte.
pub fn register(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_collation(NAME, compare)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ordenar(mut v: Vec<&str>) -> Vec<&str> {
        v.sort_by(|a, b| compare(a, b));
        v
    }

    #[test]
    fn ordena_como_diccionario_con_acentos_y_enie() {
        let desordenado = vec![
            "ZAPATO", "PIZZA", "PIÑATA", "ÁNGEL", "CAFETERA", "OLLA", "ÑOÑO", "CAFÉ", "NUEZ",
            "PINZA", "AGUA",
        ];
        assert_eq!(
            ordenar(desordenado),
            vec![
                "AGUA", "ÁNGEL", "CAFÉ", "CAFETERA", "NUEZ", "ÑOÑO", "OLLA", "PINZA", "PIÑATA",
                "PIZZA", "ZAPATO"
            ]
        );
    }

    #[test]
    fn ignora_mayusculas_y_trata_igual_acento_y_sin_acento_salvo_desempate() {
        assert_eq!(compare("José", "JOSE"), compare("josé", "jose"));
        assert_eq!(compare("abc", "ABC").is_eq(), "abc" == "ABC");
        assert!(
            compare("JOSE", "JOSÉ").is_ne(),
            "el desempate evita empates falsos"
        );
        assert!(compare("cafe", "CAFÉ") != Ordering::Equal);
    }

    #[test]
    fn el_espacio_y_los_digitos_van_antes_que_las_letras() {
        assert!(compare("COCA 600", "COCACOLA").is_lt());
        assert!(compare("7UP", "AGUA").is_lt());
    }

    #[test]
    fn sqlite_la_usa_en_order_by() {
        let conn = Connection::open_in_memory().unwrap();
        register(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE t (n TEXT);
             INSERT INTO t VALUES ('PIZZA'),('PIÑATA'),('CAFETERA'),('CAFÉ'),('PINZA');",
        )
        .unwrap();
        let mut stmt = conn
            .prepare("SELECT n FROM t ORDER BY n COLLATE ES")
            .unwrap();
        let rows: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(rows, vec!["CAFÉ", "CAFETERA", "PINZA", "PIÑATA", "PIZZA"]);
    }
}
