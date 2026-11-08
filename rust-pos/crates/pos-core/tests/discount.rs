//! Descuentos por porcentaje y aritmética de dinero sin flotantes ni pánicos (R1, R3).

use pos_core::money::Cents;
use pos_core::ops::cart::{calculate_discount, QuoteDiscountInput};

fn pct(p: f64) -> QuoteDiscountInput {
    QuoteDiscountInput {
        percent: Some(p),
        amount_cents: None,
    }
}

#[test]
fn descuento_porcentual_redondea_mitad_arriba_en_enteros() {
    // R3: 12.5 % de $10.00 = $1.25 exactos.
    assert_eq!(calculate_discount(1000, &pct(12.5)).ok(), Some(125));
    // 10 % de $9.99 = 99.9 centavos -> 100.
    assert_eq!(calculate_discount(999, &pct(10.0)).ok(), Some(100));
    // 10.5 % de $1.00 = 10.5 centavos -> 11 (mitad arriba).
    assert_eq!(calculate_discount(100, &pct(10.5)).ok(), Some(11));
}

#[test]
fn descuento_porcentual_no_pierde_precision_con_importes_grandes() {
    // $90,071,992,547,409.91 al 10 %: un f64 pierde centavos a partir de 2^53.
    let base = 9_007_199_254_740_991_i64;
    assert_eq!(
        calculate_discount(base, &pct(10.0)).ok(),
        Some(900_719_925_474_099)
    );
}

#[test]
fn descuento_porcentual_rechaza_valores_fuera_de_rango() {
    for malo in [0.0, -5.0, 100.0, 150.0, f64::NAN, f64::INFINITY] {
        assert!(
            calculate_discount(1000, &pct(malo)).is_err(),
            "{malo} debería fallar"
        );
    }
}

#[test]
fn descuento_en_monto_se_respeta_y_cero_es_error() {
    let monto = QuoteDiscountInput {
        percent: None,
        amount_cents: Some(250),
    };
    assert_eq!(calculate_discount(1000, &monto).ok(), Some(250));
    let cero = QuoteDiscountInput {
        percent: None,
        amount_cents: Some(0),
    };
    assert!(calculate_discount(1000, &cero).is_err());
}

#[test]
fn suma_y_resta_de_dinero_no_entran_en_panico_al_desbordar() {
    assert_eq!(Cents(i64::MAX) + Cents(1), Cents(i64::MAX));
    assert_eq!(Cents(i64::MIN) - Cents(1), Cents(i64::MIN));
    assert!(Cents(i64::MAX).checked_add(Cents(1)).is_err());
}
