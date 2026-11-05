//! Lector de archivos Firebird 2.x (ODS 11) en Rust puro, sin Firebird instalado.
//!
//! Port de `zyra/migration/eleventa/fdb_reader.py`. Mismo formato, mismos
//! desplazamientos medidos. El archivo no es de confianza: toda lectura va
//! acotada y cualquier inconsistencia devuelve `FdbError`. Nunca se omite en
//! silencio una fila que no se entiende.

mod bytes;
mod catalog;
mod pages;
#[cfg(test)]
mod tests;
mod value;

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use bytes::{u16_at, u32_at, u8_at};
pub use catalog::{ColumnInfo, Generator};
pub use pages::Skipped;
use value::Desc;
pub use value::{decode_text, Date, Time, Timestamp, Value};

/// El archivo no se puede leer: dañado, de otra versión o con una estructura no soportada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FdbError {
    message: String,
}

impl FdbError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for FdbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FdbError {}

/// Relación (tabla o relación del sistema) del catálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub id: u16,
    pub name: String,
    pub system: bool,
    pub format: u16,
}

/// Archivo `.fdb` de Firebird 2.x cargado en memoria, solo lectura.
pub struct FdbFile {
    pub(crate) path: PathBuf,
    pub(crate) data: Vec<u8>,
    pub(crate) page_size: usize,
    pub(crate) pages: usize,
    pub ods_major: u16,
    pub ods_minor: u16,
    pub(crate) pointer_pages: PointerPages,
    pub(crate) generator_pages: HashMap<u32, usize>,
    pub(crate) relations_cache: OnceCell<Vec<Relation>>,
    pub(crate) formats_cache: RefCell<HashMap<(u16, u16), Vec<Desc>>>,
    pub(crate) blob_pages: RefCell<HashMap<u16, HashMap<u32, usize>>>,
}

/// Páginas de punteros por relación: (número de secuencia, número de página).
type PointerPages = BTreeMap<u16, Vec<(u32, usize)>>;

/// Cabecera de página: número de secuencia y relación de la página de punteros.
const PAGE_SEQ_OFFSET: usize = 16;
const PAGE_POINTER_REL: usize = 26;

impl FdbFile {
    /// Abre un `.fdb` del disco. Lo lee completo a memoria (12 MB en Eleventa).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, FdbError> {
        let path = path.as_ref();
        let data = std::fs::read(path)
            .map_err(|exc| FdbError::new(format!("No se pudo abrir {}: {exc}", path.display())))?;
        Self::from_bytes(path, data)
    }

    /// Abre un archivo ya cargado en memoria. `path` sólo sirve para mensajes de error.
    pub fn from_bytes(path: impl Into<PathBuf>, data: Vec<u8>) -> Result<Self, FdbError> {
        let path = path.into();
        let name = path.display().to_string();
        if data.len() < 64 || data.first().copied() != Some(1) {
            return Err(FdbError::new(format!(
                "{name} no parece una base Firebird/InterBase."
            )));
        }
        let ps = usize::from(u16_at(&data, 16)?);
        let raw = u16_at(&data, 18)?;
        if ps < 1024 || ps & (ps - 1) != 0 {
            return Err(FdbError::new(format!("Tamaño de página inválido ({ps}).")));
        }
        if raw & 0x8000 == 0 {
            return Err(FdbError::new("Es una base InterBase, no Firebird."));
        }
        let ods_major = raw & 0x7FF;
        let ods_minor = u16_at(&data, 62)?;
        if ods_major != 11 {
            return Err(FdbError::new(format!(
                "Sólo se soporta ODS 11 (Firebird 2.x); el archivo es ODS {ods_major}.{ods_minor}."
            )));
        }
        let pages = data.len() / ps;
        let (pointer_pages, generator_pages) = scan_pages(&data, ps, pages)?;
        let file = Self {
            path,
            data,
            page_size: ps,
            pages,
            ods_major,
            ods_minor,
            pointer_pages,
            generator_pages,
            relations_cache: OnceCell::new(),
            formats_cache: RefCell::new(HashMap::new()),
            blob_pages: RefCell::new(HashMap::new()),
        };
        file.verify_system_relations()?;
        Ok(file)
    }

    /// Los desplazamientos medidos sólo valen si las relaciones del sistema tienen los ids esperados.
    fn verify_system_relations(&self) -> Result<(), FdbError> {
        let found: HashMap<u16, String> = self
            .relations()?
            .iter()
            .filter(|r| r.system)
            .map(|r| (r.id, r.name.clone()))
            .collect();
        for (rid, name) in catalog::SYSTEM_RELATIONS {
            if found.get(&rid).map(String::as_str) != Some(name) {
                return Err(FdbError::new(format!(
                    "La relación del sistema {rid} debería ser {name} y es {:?}: los desplazamientos medidos no aplican a este archivo.",
                    found.get(&rid)
                )));
            }
        }
        Ok(())
    }

    /// Ruta con la que se abrió el archivo.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Relaciones del catálogo ordenadas por id. Se calculan una vez.
    pub fn relations(&self) -> Result<&[Relation], FdbError> {
        if let Some(rels) = self.relations_cache.get() {
            return Ok(rels);
        }
        let rels = catalog::read_relations(self)?;
        Ok(self.relations_cache.get_or_init(|| rels).as_slice())
    }
}

/// Recorre todas las páginas: punteros por relación y páginas de generadores.
fn scan_pages(
    data: &[u8],
    ps: usize,
    page_count: usize,
) -> Result<(PointerPages, HashMap<u32, usize>), FdbError> {
    let mut pointers: PointerPages = BTreeMap::new();
    let mut generators = HashMap::new();
    for n in 0..page_count {
        let kind = u8_at(data, n * ps)?;
        if kind == pages::PAGE_POINTER {
            let rel = u16_at(data, n * ps + PAGE_POINTER_REL)?;
            let seq = u32_at(data, n * ps + PAGE_SEQ_OFFSET)?;
            pointers.entry(rel).or_default().push((seq, n));
        } else if kind == pages::PAGE_GENERATOR {
            generators.insert(u32_at(data, n * ps + PAGE_SEQ_OFFSET)?, n);
        }
    }
    for list in pointers.values_mut() {
        list.sort_unstable();
    }
    Ok((pointers, generators))
}
