//! Páginas, registros (incluidos los fragmentados y comprimidos) y BLOB de nivel 0.

use super::bytes::{sub, u16_at, u32_at, u8_at};
use super::{FdbError, FdbFile};

pub(crate) const PAGE_POINTER: u8 = 4;
pub(crate) const PAGE_DATA: u8 = 5;
pub(crate) const PAGE_GENERATOR: u8 = 9;

pub(crate) const REC_HEADER: usize = 13;
pub(crate) const FRAG_HEADER: usize = 22;
const MAX_FRAGMENTS: usize = 64;
const BLOB_HEADER: usize = 28;

pub(crate) const F_DELETED: u16 = 1;
pub(crate) const F_CHAIN: u16 = 2;
pub(crate) const F_FRAGMENT: u16 = 4;
pub(crate) const F_INCOMPLETE: u16 = 8;
pub(crate) const F_BLOB: u16 = 16;

/// Cabeza de un registro vigente, ya descomprimido y con sus fragmentos unidos.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    pub format: u8,
    pub data: Vec<u8>,
}

/// Cuántos registros se descartaron y por qué. Nada se descarta en silencio sin contarlo.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    pub deleted: usize,
    pub old_versions: usize,
    pub fragments: usize,
    pub blobs: usize,
    pub damaged: usize,
}

/// Deshace la compresión RLE: control n con signo; n>0 copia n bytes, n<0 repite el siguiente -n veces.
pub fn decompress(buf: &[u8]) -> Result<Vec<u8>, FdbError> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some(&c) = buf.get(i) {
        i += 1;
        if c == 0 {
            continue;
        }
        if c < 128 {
            let n = usize::from(c);
            out.extend_from_slice(buf.get(i..i + n).ok_or_else(truncated)?);
            i += n;
        } else {
            let fill = *buf.get(i).ok_or_else(truncated)?;
            out.extend(std::iter::repeat_n(fill, 256 - usize::from(c)));
            i += 1;
        }
    }
    Ok(out)
}

fn truncated() -> FdbError {
    FdbError::new("registro comprimido truncado")
}

impl FdbFile {
    /// Contenido de la línea `line` de la página de datos `pg`, o `None` si el slot no es válido.
    pub(crate) fn slot(&self, pg: usize, line: usize) -> Option<&[u8]> {
        let ps = self.page_size;
        if pg >= self.pages || self.data.get(pg * ps).copied()? != PAGE_DATA {
            return None;
        }
        let base = pg * ps;
        if line >= usize::from(u16_at(&self.data, base + 22).ok()?) || 24 + 4 * line + 4 > ps {
            return None;
        }
        let off = usize::from(u16_at(&self.data, base + 24 + 4 * line).ok()?);
        let len = usize::from(u16_at(&self.data, base + 26 + 4 * line).ok()?);
        if off == 0 || len < REC_HEADER || off + len > ps {
            return None;
        }
        self.data.get(base + off..base + off + len)
    }

    /// Une un registro con sus fragmentos y lo descomprime.
    fn assemble(&self, first: &[u8]) -> Result<Vec<u8>, FdbError> {
        let mut out = Vec::new();
        let mut rec = first;
        for _ in 0..MAX_FRAGMENTS {
            let flags = u16_at(rec, 10)?;
            let incomplete = flags & F_INCOMPLETE != 0;
            let header = if incomplete { FRAG_HEADER } else { REC_HEADER };
            if rec.len() < header {
                return Err(FdbError::new("cabeza de registro fragmentado truncada"));
            }
            out.extend(decompress(sub(rec, header, rec.len() - header)?)?);
            if !incomplete {
                return Ok(out);
            }
            rec = self
                .slot(u32_at(rec, 16)? as usize, usize::from(u16_at(rec, 20)?))
                .ok_or_else(|| FdbError::new("fragmento de registro inexistente"))?;
        }
        Err(FdbError::new(
            "cadena de fragmentos demasiado larga o con ciclo",
        ))
    }

    /// Páginas de datos de una relación, en el orden de sus páginas de punteros.
    pub(crate) fn data_pages(&self, rel: u16) -> Vec<usize> {
        let ps = self.page_size;
        let mut out = Vec::new();
        for &(_seq, n) in self.pointer_pages.get(&rel).into_iter().flatten() {
            let base = n * ps;
            let count = u16_at(&self.data, base + 24).unwrap_or(0);
            for i in 0..usize::from(count) {
                let o = base + 32 + 4 * i;
                if o + 4 > base + ps {
                    break;
                }
                if let Ok(pg) = u32_at(&self.data, o) {
                    let pg = pg as usize;
                    if pg > 0 && pg < self.pages {
                        out.push(pg);
                    }
                }
            }
        }
        out
    }

    /// Registros vigentes de una relación, más el conteo de lo descartado.
    pub(crate) fn live_records(&self, rel: u16) -> Result<(Vec<Record>, Skipped), FdbError> {
        let mut skipped = Skipped::default();
        let mut live = Vec::new();
        let ps = self.page_size;
        for pg in self.data_pages(rel) {
            let base = pg * ps;
            let header_ok = self.data.get(base).copied() == Some(PAGE_DATA);
            if !header_ok || u16_at(&self.data, base + 20)? != rel {
                skipped.damaged += 1;
                continue;
            }
            let count = usize::from(u16_at(&self.data, base + 22)?);
            for i in 0..count {
                if 24 + 4 * i + 4 > ps {
                    skipped.damaged += 1;
                    break;
                }
                if u16_at(&self.data, base + 24 + 4 * i)? == 0 {
                    continue;
                }
                let Some(rec) = self.slot(pg, i) else {
                    skipped.damaged += 1;
                    continue;
                };
                let flags = u16_at(rec, 10)?;
                if flags & F_BLOB != 0 {
                    skipped.blobs += 1;
                } else if flags & F_DELETED != 0 {
                    skipped.deleted += 1;
                } else if flags & F_CHAIN != 0 {
                    skipped.old_versions += 1;
                } else if flags & F_FRAGMENT != 0 {
                    skipped.fragments += 1;
                } else {
                    let format = u8_at(rec, 12)?;
                    live.push(Record {
                        format,
                        data: self.assemble(rec)?,
                    });
                }
            }
        }
        Ok((live, skipped))
    }

    /// Página de datos que tiene el BLOB con número de secuencia `seq` de la relación `rel`.
    fn page_by_sequence(&self, rel: u16, seq: u32) -> Result<Option<usize>, FdbError> {
        if !self.blob_pages.borrow().contains_key(&rel) {
            let mut map = std::collections::HashMap::new();
            for pg in self.data_pages(rel) {
                map.insert(u32_at(&self.data, pg * self.page_size + 16)?, pg);
            }
            self.blob_pages.borrow_mut().insert(rel, map);
        }
        Ok(self
            .blob_pages
            .borrow()
            .get(&rel)
            .and_then(|m| m.get(&seq).copied()))
    }

    /// BLOB de nivel 0 (cabe en el registro). Los de nivel 1 y 2 fallan con error claro.
    pub(crate) fn read_blob(&self, ident: &[u8]) -> Result<Vec<u8>, FdbError> {
        let rel = u16_at(ident, 0)?;
        let num = u32_at(ident, 4)?;
        let per_page = (self.page_size - 24) / (4 + REC_HEADER);
        let per_page = u32::try_from(per_page).map_err(|_| FdbError::new("página inválida"))?;
        let pg = self.page_by_sequence(rel, num / per_page)?;
        let rec = pg.and_then(|p| self.slot(p, (num % per_page) as usize));
        let rec = rec.ok_or_else(|| FdbError::new("registro BLOB inválido o inexistente"))?;
        if u16_at(rec, 10)? & F_BLOB == 0 || rec.len() < BLOB_HEADER {
            return Err(FdbError::new("registro BLOB inválido o inexistente"));
        }
        let level = u8_at(rec, 12)?;
        if level != 0 {
            return Err(FdbError::new(format!(
                "BLOB de nivel {level}: sólo se soporta el nivel 0"
            )));
        }
        let count = u32_at(rec, 16)?;
        let length = u32_at(rec, 20)? as usize;
        if length > rec.len() {
            return Err(FdbError::new(format!(
                "longitud de BLOB imposible ({length})"
            )));
        }
        let mut out = Vec::with_capacity(length);
        let mut data = sub(rec, BLOB_HEADER, rec.len() - BLOB_HEADER)?;
        for _ in 0..count {
            let n = usize::from(u16_at(data, 0).map_err(|_| FdbError::new("BLOB truncado"))?);
            let seg = sub(data, 2, n).map_err(|_| FdbError::new("segmento de BLOB truncado"))?;
            out.extend_from_slice(seg);
            data = sub(data, 2 + n, data.len() - 2 - n)?;
        }
        if out.len() != length {
            return Err(FdbError::new(format!(
                "longitud del BLOB {}, esperada {length}",
                out.len()
            )));
        }
        Ok(out)
    }
}
