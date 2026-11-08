//! Pruebas unitarias para Code 128 (T7.4, paridad con Zyra test_labels.py).

use pos_print::barcode::code128::{
    encode, modules, total_modules, BarcodeError, CODE_B, PATTERNS, START_B, START_C, STOP,
};

#[test]
fn tabla_de_patrones_completa() {
    assert_eq!(PATTERNS.len(), 107);
    for p in &PATTERNS[..106] {
        let sum: u32 = p.chars().map(|c| c.to_digit(10).unwrap()).sum();
        assert_eq!(sum, 11);
    }
    let stop_sum: u32 = PATTERNS[STOP as usize]
        .chars()
        .map(|c| c.to_digit(10).unwrap())
        .sum();
    assert_eq!(stop_sum, 13);
}

#[test]
fn codigo_interno_usa_el_juego_numerico() {
    // "5507" -> arranque C, 55, 07, verificador, paro
    let valores = encode("5507").unwrap();
    assert_eq!(valores[0], START_C);
    assert_eq!(&valores[1..3], &[55, 7]);
    let expected_check = ((105 + 55 + 7 * 2) % 103) as u8;
    assert_eq!(valores[3], expected_check);
    assert_eq!(valores[4], STOP);
}

#[test]
fn digitos_impares_terminan_en_juego_b() {
    let valores = encode("12345").unwrap();
    assert_eq!(&valores[0..3], &[START_C, 12, 34]);
    assert_eq!(&valores[3..5], &[CODE_B, b'5' - 32]);
}

#[test]
fn texto_con_letras_usa_el_juego_b() {
    let valores = encode("A1").unwrap();
    assert_eq!(valores[0], START_B);
    assert_eq!(&valores[1..3], &[b'A' - 32, b'1' - 32]);
}

#[test]
fn verificador_suma_ponderada_modulo_103() {
    // "PJJ123C" en juego B: 104 + 48*1 + 42*2 + 42*3 + 17*4 + 18*5 + 19*6 + 35*7 = 879 -> 879 mod 103 = 55
    let valores = encode("PJJ123C").unwrap();
    assert_eq!(valores[valores.len() - 2], 55);
}

#[test]
fn modulos_alternan_y_suman_lo_esperado() {
    let anchos = modules("5507").unwrap();
    // arranque + 2 símbolos + verificador (11 c/u) + paro (13) = 11*4 + 13 = 57
    let sum: usize = anchos.iter().map(|&w| w as usize).sum();
    assert_eq!(sum, 11 * 4 + 13);
    assert_eq!(anchos.len() % 2, 1); // Empieza y termina con barra
    assert_eq!(total_modules("5507", 10).unwrap(), sum + 20);
}

#[test]
fn rechaza_lo_que_no_cabe_o_vacio() {
    assert_eq!(encode(""), Err(BarcodeError::Empty));
    assert!(encode("ÑANDÚ").is_err());
    assert!(encode("tab\there").is_err());
}
