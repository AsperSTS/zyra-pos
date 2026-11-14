//! Tipos fuertes para dinero y cantidades exactas.
//!
//! En Zyra el dinero vive en centavos enteros (`Cents`) y las cantidades en
//! milésimas enteras (`Milli`). Nunca se usan flotantes para montos contables
//! (R1, R2, R3, R4).

use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Dinero en centavos enteros (12.50 MXN = 1250 centavos).
#[derive(
    Clone, Copy, Default, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Cents(pub i64);

/// Cantidad en milésimas de unidad (1.5 kg = 1500 milésimas, 1 pieza = 1000).
#[derive(
    Clone, Copy, Default, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Milli(pub i64);

impl Cents {
    pub const ZERO: Self = Self(0);

    pub fn new(cents: i64) -> Self {
        Self(cents)
    }

    pub fn checked_add(self, other: Self) -> Result<Self> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or_else(|| Error::msg("desbordamiento aritmético en suma de dinero"))
    }

    pub fn checked_sub(self, other: Self) -> Result<Self> {
        self.0
            .checked_sub(other.0)
            .map(Self)
            .ok_or_else(|| Error::msg("desbordamiento aritmético en resta de dinero"))
    }
}

impl Milli {
    pub const ZERO: Self = Self(0);
    pub const ONE: Self = Self(1000);

    pub fn new(milli: i64) -> Self {
        Self(milli)
    }

    pub fn checked_add(self, other: Self) -> Result<Self> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or_else(|| Error::msg("desbordamiento aritmético en suma de cantidades"))
    }

    pub fn checked_sub(self, other: Self) -> Result<Self> {
        self.0
            .checked_sub(other.0)
            .map(Self)
            .ok_or_else(|| Error::msg("desbordamiento aritmético en resta de cantidades"))
    }
}

impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let abs = self.0.abs();
        let sign = if self.0 < 0 { "-" } else { "" };
        write!(f, "{}${}.{:02}", sign, abs / 100, abs % 100)
    }
}

impl fmt::Display for Milli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let abs = self.0.abs();
        let sign = if self.0 < 0 { "-" } else { "" };
        let whole = abs / 1000;
        let frac = abs % 1000;
        if frac == 0 {
            write!(f, "{}{}", sign, whole)
        } else {
            write!(f, "{}{}.{:03}", sign, whole, frac)
        }
    }
}

/// Suma que satura en lugar de entrar en pánico. Un monto real nunca se acerca
/// a `i64::MAX`; para validar entradas del usuario se usa `checked_add`.
impl Add for Cents {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl AddAssign for Cents {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

/// Resta que satura en lugar de entrar en pánico. Ver `Add`.
impl Sub for Cents {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl SubAssign for Cents {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

/// Importe de una línea en centavos: `precio × cantidad / 1000` con redondeo comercial mitad arriba (R3, R4).
pub fn line_total(qty: Milli, price: Cents) -> Result<Cents> {
    let product = qty
        .0
        .checked_mul(price.0)
        .ok_or_else(|| Error::msg("desbordamiento al calcular importe de línea"))?;
    let half = 500i64;
    let cents = if product >= 0 {
        product
            .checked_add(half)
            .ok_or_else(|| Error::msg("desbordamiento aritmético en redondeo"))?
            / 1000
    } else {
        -(product
            .abs()
            .checked_add(half)
            .ok_or_else(|| Error::msg("desbordamiento aritmético en redondeo"))?
            / 1000)
    };
    Ok(Cents(cents))
}

/// Reparte `total` en proporción a `bases` mediante el método del resto mayor (R22).
///
/// Conserva exactamente la suma: ningún centavo se pierde ni se inventa.
pub fn allocate(total: Cents, bases: &[Cents]) -> Result<Vec<Cents>> {
    let whole: i64 = bases
        .iter()
        .try_fold(0i64, |acc, b| acc.checked_add(b.0))
        .ok_or_else(|| Error::msg("desbordamiento en suma de bases para reparto"))?;

    if total.0 < 0 || bases.is_empty() || whole <= 0 || bases.iter().any(|b| b.0 < 0) {
        return Err(Error::msg("El reparto del descuento no es posible."));
    }

    let mut shares: Vec<i64> = bases
        .iter()
        .map(|b| {
            let num = (total.0 as i128) * (b.0 as i128);
            (num / (whole as i128)) as i64
        })
        .collect();

    let remainders: Vec<i64> = bases
        .iter()
        .map(|b| {
            let num = (total.0 as i128) * (b.0 as i128);
            (num % (whole as i128)) as i64
        })
        .collect();

    let shares_sum: i64 = shares.iter().sum();
    let left = (total.0 - shares_sum) as usize;

    let mut indices: Vec<usize> = (0..bases.len()).collect();
    indices.sort_by(|&a, &b| remainders[b].cmp(&remainders[a]).then_with(|| a.cmp(&b)));

    for &i in indices.iter().take(left) {
        shares[i] += 1;
    }

    Ok(shares.into_iter().map(Cents).collect())
}

/// Divide un total en `n` abonos en centavos exactos; el residuo va al último (R42).
pub fn split_installments(total: Cents, n: u32) -> Result<Vec<Cents>> {
    if n == 0 || total.0 < 0 {
        return Err(Error::msg(
            "No se puede repartir en menos de un pago ni un total negativo.",
        ));
    }
    let count = n as i64;
    let mut base = (total
        .0
        .checked_mul(2)
        .ok_or_else(|| Error::msg("desbordamiento en cálculo de abonos"))?
        + count)
        / (2 * count);

    if total.0 - base * (count - 1) < 0 {
        base = total.0 / count;
    }

    let mut parts = vec![Cents(base); (count - 1) as usize];
    parts.push(Cents(total.0 - base * (count - 1)));
    Ok(parts)
}

/// Aplica un porcentaje de descuento con redondeo comercial mitad arriba.
///
/// `pct_milli`: 100% = 100_000 milésimas (10.5% = 10_500).
pub fn percent_off(base: Cents, pct_milli: i64) -> Result<Cents> {
    if pct_milli <= 0 {
        return Err(Error::msg(
            "El porcentaje de descuento debe ser mayor que cero.",
        ));
    }
    if pct_milli >= 100_000 {
        return Err(Error::msg(
            "Un descuento del 100 % o más deja la venta en cero.",
        ));
    }
    let product = (base.0 as i128) * (pct_milli as i128);
    let half = 50_000i128;
    let off = ((product + half) / 100_000) as i64;
    if off >= base.0 {
        return Err(Error::msg(
            "El descuento no puede ser igual o mayor al importe base.",
        ));
    }
    Ok(Cents(off))
}

/// "$1,234.56" a partir de centavos.
pub fn fmt_money(cents: i64) -> String {
    let abs = cents.unsigned_abs();
    let pesos = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in pesos.chars().enumerate() {
        if i > 0 && (pesos.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!(
        "{}${grouped}.{:02}",
        if cents < 0 { "-" } else { "" },
        abs % 100
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // R3: Redondeo comercial mitad arriba
    #[test]
    fn linea_1_15_pesos_por_1_pieza_da_115_centavos() {
        let total = line_total(Milli(1000), Cents(115)).unwrap();
        assert_eq!(total, Cents(115));
    }

    #[test]
    fn linea_redondeo_mitad_arriba_en_centavos() {
        // 1.5 unidades a $1.05 = 1.575 pesos -> 158 centavos
        let total = line_total(Milli(1500), Cents(105)).unwrap();
        assert_eq!(total, Cents(158));
    }

    // R4: Aritmética comprobada (desbordamiento)
    #[test]
    fn desbordamiento_en_line_total_devuelve_error() {
        let result = line_total(Milli(i64::MAX), Cents(i64::MAX));
        assert!(result.is_err());
    }

    // R42: Abonos con residuo al último pago
    #[test]
    fn abonos_1000_entre_3_da_333_333_334() {
        let parts = split_installments(Cents(1000), 3).unwrap();
        assert_eq!(parts, vec![Cents(333), Cents(333), Cents(334)]);
        assert_eq!(parts.iter().map(|c| c.0).sum::<i64>(), 1000);
    }

    #[test]
    fn abonos_un_solo_pago_devuelve_el_total() {
        let parts = split_installments(Cents(550), 1).unwrap();
        assert_eq!(parts, vec![Cents(550)]);
    }

    #[test]
    fn abonos_cero_pagos_o_negativo_devuelve_error() {
        assert!(split_installments(Cents(100), 0).is_err());
        assert!(split_installments(Cents(-100), 2).is_err());
    }

    // R22: Reparto de descuento por resto mayor
    #[test]
    fn reparto_100_entre_tres_partes_iguales_da_34_33_33() {
        let bases = vec![Cents(1), Cents(1), Cents(1)];
        let shares = allocate(Cents(100), &bases).unwrap();
        assert_eq!(shares, vec![Cents(34), Cents(33), Cents(33)]);
        assert_eq!(shares.iter().map(|c| c.0).sum::<i64>(), 100);
    }

    #[test]
    fn reparto_proporcional_exacto() {
        let bases = vec![Cents(100), Cents(200), Cents(300)];
        let shares = allocate(Cents(60), &bases).unwrap();
        assert_eq!(shares, vec![Cents(10), Cents(20), Cents(30)]);
        assert_eq!(shares.iter().map(|c| c.0).sum::<i64>(), 60);
    }

    #[test]
    fn reparto_invalido_devuelve_error() {
        let bases = vec![Cents(100)];
        assert!(allocate(Cents(-10), &bases).is_err());
        assert!(allocate(Cents(50), &[]).is_err());
        assert!(allocate(Cents(50), &[Cents(0)]).is_err());
        assert!(allocate(Cents(50), &[Cents(-10), Cents(20)]).is_err());
    }

    #[test]
    fn porcentaje_de_descuento_mitad_arriba() {
        // 10% de $1.00 (100 centavos) = 10 centavos
        let off = percent_off(Cents(100), 10_000).unwrap();
        assert_eq!(off, Cents(10));

        // 10% de $1.15 (115 centavos) = 11.5 centavos -> 12 centavos
        let off = percent_off(Cents(115), 10_000).unwrap();
        assert_eq!(off, Cents(12));
    }

    #[test]
    fn porcentaje_invalido_devuelve_error() {
        assert!(percent_off(Cents(100), 0).is_err());
        assert!(percent_off(Cents(100), 100_000).is_err());
        assert!(percent_off(Cents(100), 120_000).is_err());
    }

    #[test]
    fn formateo_visual_de_dinero_y_cantidad() {
        assert_eq!(Cents(1250).to_string(), "$12.50");
        assert_eq!(Cents(-50).to_string(), "-$0.50");
        assert_eq!(Milli(1500).to_string(), "1.500");
        assert_eq!(Milli(2000).to_string(), "2");
    }
}
