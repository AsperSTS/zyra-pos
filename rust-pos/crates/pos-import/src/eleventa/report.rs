//! Reporte de conciliación y controles de importación.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub name: String,
    pub expected: String,
    pub actual: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub source_name: String,
    pub sha256: String,
    pub size: u64,
    pub ods: String,
    pub rows_in: HashMap<String, usize>,
    pub rows_out: HashMap<String, usize>,
    pub controls: Vec<Control>,
    pub changes: HashMap<String, usize>,
    pub notes: Vec<String>,
}

impl ImportReport {
    pub fn ok(&self) -> bool {
        self.controls.iter().all(|c| c.ok)
    }

    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!(
            "Migración de {} (ODS {}, {} bytes)",
            self.source_name, self.ods, self.size
        ));
        lines.push(format!("SHA-256: {}", self.sha256));
        lines.push(format!(
            "Resultado: {}",
            if self.ok() {
                "TODO CUADRA"
            } else {
                "HAY DIFERENCIAS"
            }
        ));
        lines.push(String::new());

        let mut out_pairs: Vec<(&String, &usize)> = self.rows_out.iter().collect();
        out_pairs.sort_by_key(|(k, _)| (*k).clone());
        let out_str: Vec<String> = out_pairs.iter().map(|(k, v)| format!("{k} {v}")).collect();
        lines.push(format!("Filas importadas: {}", out_str.join(", ")));
        lines.push(String::new());

        lines.push("Controles:".to_string());
        for c in &self.controls {
            let status = if c.ok { "OK " } else { "FALLA" };
            let detail = if c.detail.is_empty() {
                String::new()
            } else {
                format!("  ({})", c.detail)
            };
            lines.push(format!(
                "  [{status}] {}: esperado {} · obtenido {}{detail}",
                c.name, c.expected, c.actual
            ));
        }

        if !self.changes.is_empty() {
            lines.push(String::new());
            lines.push("Normalizaciones aplicadas:".to_string());
            let mut changes_pairs: Vec<(&String, &usize)> = self.changes.iter().collect();
            changes_pairs.sort_by_key(|(k, _)| (*k).clone());
            for (rule, count) in changes_pairs {
                lines.push(format!("  {rule}: {count}"));
            }
        }

        if !self.notes.is_empty() {
            lines.push(String::new());
            lines.push("Avisos:".to_string());
            for note in &self.notes {
                lines.push(format!("  - {note}"));
            }
        }

        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporte_formatea_texto_con_exito() {
        let rep = ImportReport {
            source_name: "PDVDATA.FDB".into(),
            sha256: "aabbcc".into(),
            size: 1024,
            ods: "11.0".into(),
            rows_in: HashMap::from([("PRODUCTOS".into(), 10)]),
            rows_out: HashMap::from([("products".into(), 10)]),
            controls: vec![Control {
                name: "Productos importados".into(),
                expected: "10".into(),
                actual: "10".into(),
                ok: true,
                detail: "".into(),
            }],
            changes: HashMap::from([("texto_mayusculas".into(), 5)]),
            notes: vec!["Aviso de prueba".into()],
        };

        assert!(rep.ok());
        let text = rep.text();
        assert!(text.contains("TODO CUADRA"));
        assert!(text.contains("[OK ] Productos importados"));
        assert!(text.contains("texto_mayusculas: 5"));
        assert!(text.contains("- Aviso de prueba"));
    }
}
