//! Pruebas unitarias para EAN-13 interno (T7.4, R9).

use pos_print::barcode::ean13::{calculate_check_digit, generate_internal_ean13, verify};

#[test]
fn calculo_de_digito_verificador_ean13_estandar() {
    // Vector GS1: 400638133393 -> 1
    assert_eq!(calculate_check_digit("400638133393").unwrap(), 1);
    // Vector 200000005507 -> 7
    assert_eq!(calculate_check_digit("200000005507").unwrap(), 7);
}

#[test]
fn generacion_de_ean13_interno_con_prefijo_2() {
    let ean = generate_internal_ean13("5507").unwrap();
    assert_eq!(ean, "2000000055077");
    assert!(ean.starts_with('2'));
    assert_eq!(ean.len(), 13);
    assert!(verify(&ean));

    let ean_pequeno = generate_internal_ean13("1").unwrap();
    assert_eq!(ean_pequeno.len(), 13);
    assert!(verify(&ean_pequeno));
}

#[test]
fn verificacion_de_codigos_ean13_validos_e_invalidos() {
    assert!(verify("4006381333931"));
    assert!(verify("2000000055077"));
    assert!(!verify("4006381333932")); // Dígito incorrecto
    assert!(!verify("123")); // Demasiado corto
    assert!(!verify("abcdefghijklm")); // No numérico
}
