//! Catálogo de Firebird (relaciones, columnas, formatos, claves, generadores) y lectura de filas.
//! Desplazamientos medidos sobre Eleventa; ver docs/LECTOR_FIREBIRD.md en Zyra.

use std::collections::{BTreeMap, HashSet};

use super::bytes::{sub, u16_at};
use super::pages::{Record, Skipped};
use super::value::{decode_text, name, Desc, Value};
use super::{FdbError, FdbFile, Relation};

// Relaciones del sistema (ids fijos en ODS 11). Se verifican por nombre al abrir.
const REL_FIELDS: u16 = 2;
const REL_INDEX_SEGMENTS: u16 = 3;
const REL_RELATION_FIELDS: u16 = 5;
const REL_RELATIONS: u16 = 6;
const REL_FORMATS: u16 = 8;
const REL_GENERATORS: u16 = 20;
const REL_CONSTRAINTS: u16 = 22;

pub(crate) const SYSTEM_RELATIONS: [(u16, &str); 7] = [
    (REL_FIELDS, "RDB$FIELDS"),
    (REL_INDEX_SEGMENTS, "RDB$INDEX_SEGMENTS"),
    (REL_RELATION_FIELDS, "RDB$RELATION_FIELDS"),
    (REL_RELATIONS, "RDB$RELATIONS"),
    (REL_FORMATS, "RDB$FORMATS"),
    (REL_GENERATORS, "RDB$GENERATORS"),
    (REL_CONSTRAINTS, "RDB$RELATION_CONSTRAINTS"),
];

const NAME_LEN: usize = 31;
const GEN_PAGE_HEADER: usize = 32;

// Desplazamientos dentro del registro descomprimido.
const REL_ID: usize = 32;
const REL_SYSTEM: usize = 34;
const REL_FORMAT: usize = 38;
const REL_NAME: usize = 42;
const RF_FIELD: usize = 4;
const RF_RELATION: usize = 35;
const RF_SOURCE: usize = 66;
const RF_POSITION: usize = 288;
const RF_ID: usize = 306;
const RF_NULL: usize = 392;
const FMT_RELATION: usize = 4;
const FMT_FORMAT: usize = 6;
const FMT_BLOB: usize = 8;
const DOM_NAME: usize = 4;
const DOM_NULL: usize = 306;
const SEG_INDEX: usize = 4;
const SEG_FIELD: usize = 35;
const SEG_POSITION: usize = 66;
const CON_TYPE: usize = 35;
const CON_RELATION: usize = 46;
const CON_INDEX: usize = 83;
const GEN_NAME: usize = 4;
const GEN_ID: usize = 36;
const GEN_SYSTEM: usize = 38;

/// Columna del catálogo. `id` es el índice físico (descriptor y bit de NULL).
#[derive(Debug, Clone)]
pub(crate) struct Column {
    pub name: String,
    pub source: String,
    pub position: u16,
    pub id: usize,
    pub not_null: bool,
}

/// Información de columna para la UI y la migración.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub type_name: String,
    pub length: u16,
    pub scale: i8,
    pub not_null: bool,
}

/// Valor actual de un generador de secuencia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generator {
    pub name: String,
    pub id: u16,
    pub system: bool,
    pub value: i64,
}

/// Lee el campo de 31 bytes de nombre que empieza en `o`.
fn name_at(d: &[u8], o: usize) -> Result<String, FdbError> {
    Ok(name(sub(d, o, NAME_LEN)?))
}

pub(crate) fn read_relations(file: &FdbFile) -> Result<Vec<Relation>, FdbError> {
    let (live, _) = file.live_records(REL_RELATIONS)?;
    let mut rels = Vec::new();
    for rec in &live {
        let d = &rec.data;
        if d.len() < REL_NAME + NAME_LEN {
            continue;
        }
        let rname = name_at(d, REL_NAME)?;
        if !rname.is_empty() {
            rels.push(Relation {
                id: u16_at(d, REL_ID)?,
                name: rname,
                system: u16_at(d, REL_SYSTEM)? != 0,
                format: u16_at(d, REL_FORMAT)?,
            });
        }
    }
    rels.sort_by_key(|r| r.id);
    Ok(rels)
}

impl FdbFile {
    /// Nombres de tablas de usuario, ordenados.
    pub fn list_tables(&self) -> Result<Vec<String>, FdbError> {
        let mut names: Vec<String> = self
            .relations()?
            .iter()
            .filter(|r| !r.system)
            .map(|r| r.name.clone())
            .collect();
        names.sort();
        Ok(names)
    }

    /// Columnas de una tabla de usuario, con tipo, longitud, escala y NOT NULL.
    pub fn describe_table(&self, table: &str) -> Result<Vec<ColumnInfo>, FdbError> {
        let (_rel, cols, descs) = self.table(table)?;
        let domains = self.domains_not_null()?;
        cols.iter()
            .map(|c| {
                let d = descs
                    .get(c.id)
                    .ok_or_else(|| FdbError::new(format!("{table}: columna sin formato")))?;
                Ok(ColumnInfo {
                    name: c.name.clone(),
                    type_name: d.type_name(),
                    length: d.length,
                    scale: d.scale,
                    not_null: c.not_null || domains.contains(&c.source),
                })
            })
            .collect()
    }

    /// Nombres de columnas y todas las filas vigentes en orden lógico. Falla fuerte ante una fila ilegible.
    pub fn read_table(&self, table: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), FdbError> {
        let (cols, rows) = self.read_rows(table)?;
        Ok((cols.into_iter().map(|c| c.name).collect(), rows))
    }

    /// Cuenta las filas vigentes de una tabla. Usa la misma regla que `read_table`.
    pub fn row_count(&self, table: &str) -> Result<usize, FdbError> {
        let rel = self.user_relation(table)?;
        Ok(self.live_records(rel.id)?.0.len())
    }

    /// Lo que se descartó al leer una tabla (borrados, versiones viejas, fragmentos, BLOB, dañados).
    pub fn skipped(&self, table: &str) -> Result<Skipped, FdbError> {
        let rel = self.user_relation(table)?;
        Ok(self.live_records(rel.id)?.1)
    }

    /// Columnas de clave primaria por tabla, en el orden del índice.
    pub fn primary_keys(&self) -> Result<BTreeMap<String, Vec<String>>, FdbError> {
        let index_of = self.primary_key_indexes()?;
        let mut segments: BTreeMap<String, Vec<(u16, String)>> = BTreeMap::new();
        let (live, _) = self.live_records(REL_INDEX_SEGMENTS)?;
        for rec in &live {
            let d = &rec.data;
            if d.len() >= SEG_POSITION + 2 {
                let idx = name_at(d, SEG_INDEX)?;
                segments
                    .entry(idx)
                    .or_default()
                    .push((u16_at(d, SEG_POSITION)?, name_at(d, SEG_FIELD)?));
            }
        }
        let mut out = BTreeMap::new();
        for (table, idx) in index_of {
            let mut parts = segments.get(&idx).cloned().unwrap_or_default();
            parts.sort();
            out.insert(table, parts.into_iter().map(|(_, field)| field).collect());
        }
        Ok(out)
    }

    /// Valor actual de cada generador de usuario, ordenado por nombre.
    pub fn generators(&self) -> Result<Vec<Generator>, FdbError> {
        let per_page = (self.page_size - GEN_PAGE_HEADER) / 8;
        let (live, _) = self.live_records(REL_GENERATORS)?;
        let mut out = Vec::new();
        for rec in &live {
            let d = &rec.data;
            if d.len() < GEN_SYSTEM + 2 {
                continue;
            }
            let gname = name_at(d, GEN_NAME)?;
            let gid = u16_at(d, GEN_ID)?;
            let page_no = (usize::from(gid) / per_page) as u32;
            let pg = *self.generator_pages.get(&page_no).ok_or_else(|| {
                FdbError::new(format!(
                    "generador {gname}: sin página de valores (id {gid})"
                ))
            })?;
            let at = pg * self.page_size + GEN_PAGE_HEADER + 8 * (usize::from(gid) % per_page);
            let value = super::bytes::i64_at(&self.data, at)?;
            out.push(Generator {
                name: gname,
                id: gid,
                system: u16_at(d, GEN_SYSTEM)? != 0,
                value,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn user_relation(&self, table: &str) -> Result<Relation, FdbError> {
        self.relations()?
            .iter()
            .find(|r| r.name == table && !r.system)
            .cloned()
            .ok_or_else(|| FdbError::new(format!("La tabla {table:?} no existe en el archivo.")))
    }

    fn domains_not_null(&self) -> Result<HashSet<String>, FdbError> {
        let (live, _) = self.live_records(REL_FIELDS)?;
        let mut out = HashSet::new();
        for rec in &live {
            let d = &rec.data;
            if d.len() >= DOM_NULL + 2 && u16_at(d, DOM_NULL)? == 1 {
                out.insert(name_at(d, DOM_NAME)?);
            }
        }
        Ok(out)
    }

    /// Índice de la clave primaria de cada tabla: tabla → nombre del índice.
    fn primary_key_indexes(&self) -> Result<BTreeMap<String, String>, FdbError> {
        let (live, _) = self.live_records(REL_CONSTRAINTS)?;
        let mut out = BTreeMap::new();
        for rec in &live {
            let d = &rec.data;
            if d.len() < CON_INDEX + NAME_LEN {
                continue;
            }
            let kind = decode_text(sub(d, CON_TYPE, 11)?);
            if kind.trim() == "PRIMARY KEY" {
                out.insert(name_at(d, CON_RELATION)?, name_at(d, CON_INDEX)?);
            }
        }
        Ok(out)
    }

    fn columns(&self, table: &str) -> Result<Vec<Column>, FdbError> {
        let (live, _) = self.live_records(REL_RELATION_FIELDS)?;
        let mut cols = Vec::new();
        for rec in &live {
            let d = &rec.data;
            if d.len() < RF_NULL + 2 || name_at(d, RF_RELATION)? != table {
                continue;
            }
            cols.push(Column {
                name: name_at(d, RF_FIELD)?,
                source: name_at(d, RF_SOURCE)?,
                position: u16_at(d, RF_POSITION)?,
                id: usize::from(u16_at(d, RF_ID)?),
                not_null: u16_at(d, RF_NULL)? == 1,
            });
        }
        cols.sort_by_key(|c| c.position);
        Ok(cols)
    }

    /// Formato `number` de la relación `rel`: descriptor por columna, leído de su BLOB.
    fn format(&self, rel: u16, number: u16) -> Result<Vec<Desc>, FdbError> {
        let key = (rel, number);
        if let Some(descs) = self.formats_cache.borrow().get(&key) {
            return Ok(descs.clone());
        }
        let (live, _) = self.live_records(REL_FORMATS)?;
        let mut ident = None;
        for rec in &live {
            let d = &rec.data;
            if d.len() >= FMT_BLOB + 8
                && u16_at(d, FMT_RELATION)? == rel
                && u16_at(d, FMT_FORMAT)? == number
            {
                ident = Some(sub(d, FMT_BLOB, 8)?.to_vec());
            }
        }
        let ident = ident.ok_or_else(|| {
            FdbError::new(format!(
                "formato {number} de la relación {rel} no encontrado"
            ))
        })?;
        let blob = self.read_blob(&ident)?;
        if blob.is_empty() || blob.len() % Desc::SIZE != 0 {
            return Err(FdbError::new(format!(
                "descriptor de formato de {} bytes no es múltiplo de {}",
                blob.len(),
                Desc::SIZE
            )));
        }
        let descs = (0..blob.len() / Desc::SIZE)
            .map(|i| Desc::parse(&blob, i * Desc::SIZE))
            .collect::<Result<Vec<_>, _>>()?;
        self.formats_cache.borrow_mut().insert(key, descs.clone());
        Ok(descs)
    }

    /// Relación, columnas y descriptores de una tabla de usuario, con sus verificaciones de consistencia.
    fn table(&self, table: &str) -> Result<(Relation, Vec<Column>, Vec<Desc>), FdbError> {
        let rel = self.user_relation(table)?;
        let cols = self.columns(table)?;
        let mut ids: Vec<usize> = cols.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        if ids.iter().enumerate().any(|(i, &id)| i != id) {
            return Err(FdbError::new(format!(
                "{table}: los field_id no son una permutación de 0..{}",
                cols.len()
            )));
        }
        let descs = self.format(rel.id, rel.format)?;
        if descs.len() != cols.len() {
            return Err(FdbError::new(format!(
                "{table}: {} columnas en el catálogo y {} en el formato",
                cols.len(),
                descs.len()
            )));
        }
        Ok((rel, cols, descs))
    }

    fn read_rows(&self, table: &str) -> Result<(Vec<Column>, Vec<Vec<Value>>), FdbError> {
        let (rel, cols, _descs) = self.table(table)?;
        let (live, _) = self.live_records(rel.id)?;
        let mut rows = Vec::with_capacity(live.len());
        for rec in &live {
            let fdescs = self.format(rel.id, u16::from(rec.format))?;
            rows.push(self.decode_row(&cols, &fdescs, rec)?);
        }
        Ok((cols, rows))
    }

    /// Una fila en orden lógico. Un formato viejo puede tener menos columnas: las que faltan son NULL.
    fn decode_row(
        &self,
        cols: &[Column],
        fdescs: &[Desc],
        rec: &Record,
    ) -> Result<Vec<Value>, FdbError> {
        let mut row = Vec::with_capacity(cols.len());
        for c in cols {
            let desc = fdescs.get(c.id);
            let null_byte = rec.data.get(c.id / 8);
            match (desc, null_byte) {
                (Some(d), Some(&b)) if (b >> (c.id % 8)) & 1 == 0 => {
                    row.push(self.decode_value(&rec.data, d)?)
                }
                _ => row.push(Value::Null),
            }
        }
        Ok(row)
    }
}
