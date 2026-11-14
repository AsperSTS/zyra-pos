//! Importación sin datos personales, para desarrollo y capturas (R72).
//!
//! Conserva lo que hace útil la base para probar —productos, precios, existencias, folios,
//! totales, turnos— y cambia lo que identifica a una persona o es texto libre: nombres de
//! cajeros, notas de venta y motivos de movimientos. Los prefijos con los que el importador
//! clasifica cada movimiento se conservan, así el resultado contable es el mismo.

use super::source::User;
use super::SourceData;

/// Prefijos de `HISTORIAL` que `normalize::classify_movement` reconoce.
const STOCK_PREFIXES: [(&str, &str); 4] = [
    ("venta", "Venta"),
    ("devol", "Devolución"),
    ("alta inicial", "Alta inicial"),
    ("recep", "Recepción"),
];

/// Prefijo de los movimientos de caja que el importador trata como faltante del corte.
const CASH_SHORTAGE: &str = "efectivo faltante";

fn stock_description(original: &str) -> String {
    let lower = original.trim().to_lowercase();
    STOCK_PREFIXES
        .iter()
        .find(|(prefix, _)| lower.starts_with(prefix))
        .map(|(_, shown)| (*shown).to_string())
        .unwrap_or_else(|| "Ajuste".to_string())
}

fn cash_description(original: &str) -> String {
    if original.to_lowercase().starts_with(CASH_SHORTAGE) {
        "Efectivo faltante".to_string()
    } else {
        "Movimiento de caja".to_string()
    }
}

/// Quita de las tablas leídas todo texto libre y nombre de persona.
pub(crate) fn scrub(src: &mut SourceData) {
    src.anonymous = true;
    for sale in &mut src.sales {
        sale.notes.clear();
    }
    for refund in &mut src.refunds {
        refund.cashier = "CAJERO".to_string();
    }
    for entry in &mut src.history {
        entry.description = stock_description(&entry.description);
    }
    for movement in &mut src.moves {
        movement.description = cash_description(&movement.description);
    }
}

/// Cambia el nombre y el usuario de cada cajero por uno genérico y estable.
pub(crate) fn scrub_users(users: &mut [User]) {
    for user in users {
        user.full_name = format!("CAJERO {}", user.id);
        user.username = format!("cajero{}", user.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eleventa::normalize::classify_movement;

    // R72: la copia para desarrollo no lleva nombres ni texto libre.
    #[test]
    fn los_cajeros_quedan_con_nombre_generico() {
        let mut users = vec![User {
            id: 7,
            username: "maria.l".into(),
            full_name: "María López".into(),
        }];
        scrub_users(&mut users);
        assert_eq!(users[0].full_name, "CAJERO 7");
        assert_eq!(users[0].username, "cajero7");
    }

    // R72: el texto libre se va, pero cada movimiento se sigue clasificando igual.
    #[test]
    fn el_motivo_se_cambia_sin_alterar_la_clasificacion_del_movimiento() {
        for original in [
            "Venta ticket 55 a Juan Pérez",
            "Devolución de Ana",
            "Alta inicial",
            "Recepción proveedor Sabritas",
            "Se lo llevó el primo",
        ] {
            let shown = stock_description(original);
            assert_eq!(classify_movement(&shown), classify_movement(original));
            assert!(!shown.contains("Juan") && !shown.contains("Ana") && !shown.contains("primo"));
        }
        assert_eq!(
            cash_description("Efectivo faltante en corte de Pedro"),
            "Efectivo faltante"
        );
        assert_eq!(cash_description("Pago a Don Luis"), "Movimiento de caja");
    }
}
