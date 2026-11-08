//! Pruebas del módulo.

use super::*;

#[test]
fn pbkdf2_coincide_con_vector_de_prueba_de_python() {
    let salt = "0123456789abcdef0123456789abcdef";
    let (digest, _) = hash_pin("1234", Some(salt));
    assert_eq!(
        digest,
        "30fcd04f09604c7b4efff6964bfba48b1ff4b08def36ce664c63ecaada4851fc"
    );
}

#[test]
fn verificacion_de_pin_valido_e_invalido() {
    let (digest, salt) = hash_pin("8306", None);
    let stored = format_pin_hash(&digest, &salt);
    assert!(verify_pin("8306", &stored));
    assert!(!verify_pin("0000", &stored));
}

#[test]
fn rechaza_pines_invalidos_y_debiles() {
    assert!(validate_pin("123").is_err());
    assert!(validate_pin("12345").is_err());
    assert!(validate_pin("abcd").is_err());
    assert!(matches!(validate_pin("1234"), Err(CoreError::WeakPin(_))));
    assert!(matches!(validate_pin("0000"), Err(CoreError::WeakPin(_))));
    assert!(validate_pin("8306").is_ok());
}

#[test]
fn permisos_por_rol_coinciden_con_zyra() {
    assert!(permissions(Role::Cashier).contains(&Permission::Vender));
    assert!(!permissions(Role::Cashier).contains(&Permission::EntradaStock));
    assert!(permissions(Role::Admin).contains(&Permission::EntradaStock));
    assert!(!permissions(Role::Admin).contains(&Permission::RestaurarRespaldo));
    assert!(permissions(Role::Owner).contains(&Permission::RestaurarRespaldo));
}
