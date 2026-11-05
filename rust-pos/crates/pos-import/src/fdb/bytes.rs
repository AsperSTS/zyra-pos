//! Lecturas acotadas sobre bytes no confiables. Nunca indexan: toda lectura
//! fuera de rango devuelve `FdbError` en lugar de entrar en pánico.

use super::FdbError;

pub(crate) fn sub(b: &[u8], start: usize, len: usize) -> Result<&[u8], FdbError> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| FdbError::new("rango de bytes desbordado"))?;
    b.get(start..end).ok_or_else(|| {
        FdbError::new(format!(
            "lectura fuera del rango ({start}+{len} > {})",
            b.len()
        ))
    })
}

pub(crate) fn u8_at(b: &[u8], o: usize) -> Result<u8, FdbError> {
    b.get(o)
        .copied()
        .ok_or_else(|| FdbError::new(format!("byte {o} fuera del rango")))
}

pub(crate) fn u16_at(b: &[u8], o: usize) -> Result<u16, FdbError> {
    let s = sub(b, o, 2)?;
    Ok(u16::from_le_bytes([u8_at(s, 0)?, u8_at(s, 1)?]))
}

pub(crate) fn u32_at(b: &[u8], o: usize) -> Result<u32, FdbError> {
    let s = sub(b, o, 4)?;
    Ok(u32::from_le_bytes([
        u8_at(s, 0)?,
        u8_at(s, 1)?,
        u8_at(s, 2)?,
        u8_at(s, 3)?,
    ]))
}

pub(crate) fn i32_at(b: &[u8], o: usize) -> Result<i32, FdbError> {
    Ok(u32_at(b, o)? as i32)
}

pub(crate) fn i64_at(b: &[u8], o: usize) -> Result<i64, FdbError> {
    let s = sub(b, o, 8)?;
    let mut arr = [0u8; 8];
    for (i, slot) in arr.iter_mut().enumerate() {
        *slot = u8_at(s, i)?;
    }
    Ok(i64::from_le_bytes(arr))
}
