//! Cifrado de respaldos con código de recuperación (R73, T7.5).

use pos_core::backup_crypto::{decrypt_backup, encrypt_backup, generate_recovery_code};

#[test]
fn el_codigo_tiene_8_grupos_de_4_y_no_se_repite() {
    let a = generate_recovery_code();
    let b = generate_recovery_code();
    assert_ne!(a, b);
    assert_eq!(a.split('-').count(), 8);
    assert!(a.split('-').all(|g| g.len() == 4));
}

#[test]
fn cifrar_y_descifrar_devuelve_los_mismos_bytes() {
    let code = generate_recovery_code();
    let plain = b"base de datos de la tienda".to_vec();
    let blob = encrypt_backup(&plain, &code).unwrap();
    assert!(!blob.windows(plain.len()).any(|w| w == plain.as_slice()));
    assert_eq!(decrypt_backup(&blob, &code).unwrap(), plain);
}

#[test]
fn el_codigo_se_acepta_en_minusculas_y_sin_guiones() {
    let code = generate_recovery_code();
    let blob = encrypt_backup(b"datos", &code).unwrap();
    let tecleado = code.replace('-', " ").to_lowercase();
    assert_eq!(decrypt_backup(&blob, &tecleado).unwrap(), b"datos");
}

#[test]
fn un_codigo_incorrecto_no_abre_el_respaldo() {
    let blob = encrypt_backup(b"datos", &generate_recovery_code()).unwrap();
    assert!(decrypt_backup(&blob, &generate_recovery_code()).is_err());
}

#[test]
fn un_respaldo_alterado_se_rechaza() {
    let code = generate_recovery_code();
    let mut blob = encrypt_backup(b"datos importantes", &code).unwrap();
    let last = blob.len() - 1;
    blob[last] ^= 0x01;
    assert!(decrypt_backup(&blob, &code).is_err());
}

#[test]
fn archivos_cortos_o_ajenos_y_codigos_mal_formados_fallan_sin_panico() {
    let code = generate_recovery_code();
    assert!(decrypt_backup(b"", &code).is_err());
    assert!(decrypt_backup(b"ZYRAB1corto", &code).is_err());
    assert!(decrypt_backup(&[0u8; 64], &code).is_err());
    assert!(encrypt_backup(b"x", "ABC").is_err());
}

#[test]
fn dos_cifrados_del_mismo_texto_son_distintos() {
    let code = generate_recovery_code();
    assert_ne!(
        encrypt_backup(b"igual", &code).unwrap(),
        encrypt_backup(b"igual", &code).unwrap()
    );
}
