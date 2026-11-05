//! Pruebas unitarias del lector de Firebird (sin archivo real).
//! Port de `tests/test_fdb_reader.py` de Zyra.

use super::pages::decompress;
use super::value::{
    date_from_firebird_days, decode_plain, decode_text, name, time_from_units, Desc, Value,
};
use super::{FdbError, FdbFile};

fn desc(dtype: u8, length: u16, offset: usize, scale: i8) -> Desc {
    Desc {
        dtype,
        scale,
        length,
        sub_type: 0,
        offset,
    }
}

#[test]
fn descomprime_casos_validos() {
    assert_eq!(decompress(&[]).unwrap_or_default(), Vec::<u8>::new());
    assert_eq!(
        decompress(&[3, b'a', b'b', b'c']).unwrap_or_default(),
        b"abc"
    );
    assert_eq!(decompress(&[0xFD, b'x']).unwrap_or_default(), b"xxx");
    assert_eq!(decompress(&[0, 2, b'h', b'i']).unwrap_or_default(), b"hi");
    let mixto = [2, 7, 0xDE, 0xE0, 0, 1, 9];
    let mut esperado = vec![7, 0xDE];
    esperado.extend(std::iter::repeat_n(0, 32));
    esperado.push(9);
    assert_eq!(decompress(&mixto).unwrap_or_default(), esperado);
}

#[test]
fn descompresion_truncada_falla() {
    assert!(decompress(&[5, b'a']).is_err());
    assert!(decompress(&[0xFE]).is_err());
}

#[test]
fn decodifica_texto_win1252() {
    assert_eq!(decode_text(&[0x4D, 0x55, 0xD1, 0x45, 0x43, 0x41]), "MUÑECA");
    assert_eq!(decode_text(&[0x80]), "€");
    assert_eq!(decode_text(&[0x81]), "\u{0081}");
}

#[test]
fn hora_de_firebird() {
    let cero = time_from_units(0).ok();
    assert_eq!(
        cero.map(|t| (t.hour, t.minute, t.second, t.micros)),
        Some((0, 0, 0, 0))
    );
    let t = time_from_units(13 * 36_000_000 + 17 * 600_000 + 22 * 10_000 + 1640).ok();
    assert_eq!(
        t.map(|t| (t.hour, t.minute, t.second, t.micros)),
        Some((13, 17, 22, 164_000))
    );
    assert!(time_from_units(86_400 * 10_000).is_err());
}

#[test]
fn fecha_de_firebird() {
    let cero = date_from_firebird_days(0);
    assert_eq!((cero.year, cero.month, cero.day), (1858, 11, 17));
    let unix = date_from_firebird_days(40_587);
    assert_eq!((unix.year, unix.month, unix.day), (1970, 1, 1));
}

#[test]
fn nombre_de_identificador() {
    assert_eq!(name(b"PRODUCTOS                       "), "PRODUCTOS");
    assert_eq!(name("MUÑECA".as_bytes()), "");
}

#[test]
fn decodifica_valores_nativos() {
    let mut rec = vec![0xFF, 0xFF, 0xFF, 0xFF];
    rec.extend_from_slice(&1_650_000i64.to_le_bytes());
    rec.extend_from_slice(b"ab   ");
    assert_eq!(
        decode_plain(&rec, &desc(9, 4, 0, 0)).ok(),
        Some(Value::Int(-1))
    );
    assert_eq!(
        decode_plain(&rec, &desc(19, 8, 4, -4)).ok(),
        Some(Value::Decimal {
            mantissa: 1_650_000,
            scale: -4
        })
    );
    assert_eq!(
        decode_plain(&rec, &desc(1, 5, 12, 0)).ok(),
        Some(Value::Text("ab".into()))
    );
}

#[test]
fn descriptor_dañado_falla_con_error_claro() {
    let rec = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0];
    let casos = [
        desc(9, 4, 100, 0),
        desc(9, 1, 0, 0),
        desc(3, 10, 0, 0),
        desc(9, 4, 0, -40),
        desc(99, 4, 0, 0),
    ];
    for caso in casos {
        assert!(
            decode_plain(&rec, &caso).is_err(),
            "debería fallar: {caso:?}"
        );
    }
}

#[test]
fn rechaza_archivos_que_no_son_firebird() {
    let mut ib = vec![0u8; 8192];
    ib[0] = 1;
    ib[16] = 0;
    ib[17] = 16;
    ib[18] = 11;
    let mut ods12 = ib.clone();
    ods12[18] = 12;
    ods12[19] = 0x80;
    let mut pagina_mala = ib.clone();
    pagina_mala[16] = 0;
    pagina_mala[17] = 0x0C;
    pagina_mala[18] = 11;
    pagina_mala[19] = 0x80;
    let casos: Vec<Vec<u8>> = vec![vec![], vec![0xAB; 4096], ib, ods12, pagina_mala];
    for datos in casos {
        assert!(FdbFile::from_bytes("caso.fdb", datos).is_err());
    }
}

#[test]
fn error_muestra_el_mensaje() {
    let e = FdbError::new("archivo dañado");
    assert_eq!(e.message(), "archivo dañado");
    assert_eq!(e.to_string(), "archivo dañado");
}
