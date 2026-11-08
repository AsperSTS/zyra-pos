//! El catálogo de eventos es la única fuente de los nombres de `kind` (AGENTS: nunca renombrar un kind).

use std::fs;
use std::path::Path;

use pos_core::EventKind;

fn fuentes_de_ops() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("ops");
    let mut out = Vec::new();
    for entrada in fs::read_dir(dir).unwrap() {
        let ruta = entrada.unwrap().path();
        if ruta.extension().is_some_and(|e| e == "rs") {
            let texto = fs::read_to_string(&ruta).unwrap();
            // Solo el código de producción: lo que sigue a #[cfg(test)] no cuenta.
            let produccion = texto.split("#[cfg(test)]").next().unwrap_or("").to_string();
            out.push((ruta.display().to_string(), produccion));
        }
    }
    out
}

#[test]
fn los_kinds_heredados_se_reconocen_y_conservan_su_nombre() {
    for nombre in [
        "product.upsert",
        "customer.upsert",
        "loan.granted",
        "loan.payment",
        "payment.received",
    ] {
        let kind = EventKind::from(nombre);
        assert!(
            !matches!(kind, EventKind::Unknown(_)),
            "{nombre} debe estar en el catálogo"
        );
        assert_eq!(kind.as_str(), nombre);
    }
}

#[test]
fn ops_no_escribe_nombres_de_evento_a_mano() {
    for (ruta, texto) in fuentes_de_ops() {
        for (n, linea) in texto.lines().enumerate() {
            let a_mano = linea.contains("kind: \"") || linea.contains("NewEvent::new(\"");
            assert!(
                !a_mano,
                "{ruta}:{}: usar EventKind en lugar de un texto: {}",
                n + 1,
                linea.trim()
            );
        }
    }
}
