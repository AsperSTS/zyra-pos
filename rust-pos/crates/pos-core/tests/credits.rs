//! Pruebas de integración para créditos, fiados y préstamos (R41–R46).

use pos_core::auth::{Actor, Role};
use pos_core::now_ms;
use pos_core::ops::cash::open_cash;
use pos_core::ops::credits::{
    add_credit_payment, create_fixed_credit, create_flexible_credit, create_loan_credit,
    CreditPaymentInput, FixedCreditInput, FlexibleCreditInput, LoanCreditInput, FREQ_WEEKLY,
};
use pos_core::ops::loans::{upsert_customer, CustomerInput};
use pos_core::queries::cash::cash_status;
use pos_core::queries::credits::{credit_detail, credit_totals};
use pos_core::queries::customers::{credit_aging, customer_statement, list_customers};
use pos_core::store::Store;

fn actor_owner() -> Actor {
    let now = now_ms();
    Actor::new("u-owner", "Dueño", Role::Owner, now).with_step_up(now + 3_600_000)
}

fn create_test_customer(actor: &Actor, store: &mut Store, name: &str) -> String {
    let c = upsert_customer(
        actor,
        store,
        CustomerInput {
            id: None,
            name: name.to_string(),
            phone: Some("5512345678".to_string()),
            note: None,
            ..Default::default()
        },
    )
    .expect("crear cliente");
    c["id"].as_str().expect("id cliente").to_string()
}

#[test]
fn prueba_fiado_flexible_y_liquidacion_exacta() {
    // R41: Tipo flexible
    // R45: Liquidado = saldo exacto en centavos igual a 0
    // R46: Localmente un abono no puede exceder el saldo
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja 1").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura").unwrap();
    let customer_id = create_test_customer(&actor, &mut store, "Doña Rosa");

    let created = create_flexible_credit(
        &actor,
        &mut store,
        FlexibleCreditInput {
            customer_id: customer_id.clone(),
            amount_cents: 50_000, // $500.00
            notes: Some("Fiado de despensa".into()),
        },
    )
    .expect("crear fiado flexible");

    let credit_id = created["creditId"].as_str().unwrap().to_string();

    let detail = credit_detail(&store.conn, &credit_id, now_ms())
        .expect("detalle")
        .expect("existe credito");
    assert_eq!(detail["term_type"], "flexible"); // R41
    assert_eq!(detail["principal_cents"], 50_000);
    assert_eq!(detail["balance_cents"], 50_000);
    assert_eq!(detail["status"], "al_corriente");

    // Primer abono parcial de $200.00
    add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 20_000,
            method: Some("efectivo".into()),
            note: Some("Primer abono".into()),
        },
    )
    .expect("abono 1");

    let detail2 = credit_detail(&store.conn, &credit_id, now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(detail2["paid_cents"], 20_000);
    assert_eq!(detail2["balance_cents"], 30_000);

    // Intento de abonar más del saldo restante ($400 cuando debe $300) -> rechazado localmente (R46)
    let err = add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 40_000,
            method: Some("efectivo".into()),
            note: None,
        },
    );
    assert!(
        err.is_err(),
        "no debe permitir abono superior al saldo local (R46)"
    );

    // Abono exacto de los $300 restantes -> liquidado (R45)
    add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 30_000,
            method: Some("efectivo".into()),
            note: Some("Liquidación final".into()),
        },
    )
    .expect("abono liquidacion");

    let detail3 = credit_detail(&store.conn, &credit_id, now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(detail3["balance_cents"], 0);
    assert_eq!(detail3["status"], "liquidado"); // R45
}

#[test]
fn prueba_credito_a_plazos_calendario_y_residuo() {
    // R42: Plazos 1 a 60 pagos, residuo al último pago
    // R43: Enganche >= 0 y < total. Lo financiado = total - enganche
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja 1").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura para enganche").unwrap();

    let customer_id = create_test_customer(&actor, &mut store, "Don Carlos");

    // Total $150.00 (15_000 cents), enganche $50.00 (5_000 cents), financiado = 10_000 cents
    // Dividido en 3 pagos semanales: 10_000 / 3 = 3333, 3333, y residuo al último = 3334 (R42)
    let created = create_fixed_credit(
        &actor,
        &mut store,
        FixedCreditInput {
            customer_id: customer_id.clone(),
            total_amount_cents: 15_000,
            installment_count: 3,
            frequency: Some(FREQ_WEEKLY.into()),
            down_payment_cents: Some(5_000),
            item_description: Some("Pantalón de vestir".into()),
            notes: None,
            first_due_date_ms: None,
            sale_id: None,
        },
    )
    .expect("crear credito a plazos");

    let credit_id = created["creditId"].as_str().unwrap().to_string();

    let detail = credit_detail(&store.conn, &credit_id, now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(detail["term_type"], "plazos"); // R41
    assert_eq!(detail["principal_cents"], 10_000); // R43: financiado = total - enganche
    assert_eq!(detail["down_payment_cents"], 5_000);

    let installments = detail["installments"].as_array().expect("lista plazos");
    assert_eq!(installments.len(), 3); // R42

    // Residuo al último pago: 3333, 3333, 3334
    assert_eq!(installments[0]["amount_cents"], 3_333);
    assert_eq!(installments[1]["amount_cents"], 3_333);
    assert_eq!(installments[2]["amount_cents"], 3_334); // R42

    // Enganche entró a la caja automáticamente (R40, R43)
    let c = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c["expected_cents"], 105_000); // 100_000 apertura + 5_000 enganche
}

#[test]
fn prueba_aplicacion_secuencial_al_plazo_mas_viejo() {
    // R44: Un abono se aplica al pago más viejo sin liquidar primero
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja 1").unwrap();
    open_cash(&actor, &mut store, 100_000, "Apertura").unwrap();
    let customer_id = create_test_customer(&actor, &mut store, "Mateo");

    let created = create_fixed_credit(
        &actor,
        &mut store,
        FixedCreditInput {
            customer_id: customer_id.clone(),
            total_amount_cents: 9_000, // 3 plazos de $30.00
            installment_count: 3,
            frequency: Some(FREQ_WEEKLY.into()),
            down_payment_cents: None,
            item_description: Some("Camisa".into()),
            notes: None,
            first_due_date_ms: None,
            sale_id: None,
        },
    )
    .expect("crear credito");

    let credit_id = created["creditId"].as_str().unwrap().to_string();

    // Abono de $35.00 (3_500 cents) -> debe liquidar plazo 1 ($30.00) y abonar $5.00 al plazo 2 (R44)
    add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 3_500,
            method: Some("efectivo".into()),
            note: None,
        },
    )
    .expect("abono secuencial");

    let detail = credit_detail(&store.conn, &credit_id, now_ms())
        .unwrap()
        .unwrap();
    let insts = detail["installments"].as_array().unwrap();

    // Plazo 1: totalmente cubierto
    assert_eq!(insts[0]["paid_cents"], 3_000);
    assert_eq!(insts[0]["pending_cents"], 0);
    assert_eq!(insts[0]["is_paid"], true);

    // Plazo 2: parcialmente cubierto ($5.00 abonados de $30.00)
    assert_eq!(insts[1]["paid_cents"], 500);
    assert_eq!(insts[1]["pending_cents"], 2_500);
    assert_eq!(insts[1]["is_paid"], false);

    // Plazo 3: sin abonos aún
    assert_eq!(insts[2]["paid_cents"], 0);
    assert_eq!(insts[2]["pending_cents"], 3_000);
    assert_eq!(insts[2]["is_paid"], false);
}

#[test]
fn prueba_prestamo_desde_caja_y_reembolso() {
    // R41: Tipo prestamo (puede salir de caja)
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja 1").unwrap();
    open_cash(&actor, &mut store, 200_000, "Apertura para prestamo").unwrap();
    let customer_id = create_test_customer(&actor, &mut store, "Tío José");

    // Préstamo de $500.00 saliendo de caja
    let loan = create_loan_credit(
        &actor,
        &mut store,
        LoanCreditInput {
            customer_id: customer_id.clone(),
            amount_cents: 50_000,
            notes: Some("Préstamo de emergencia".into()),
            from_cash: true,
            due_date_ms: None,
        },
    )
    .expect("otorgar prestamo");

    let credit_id = loan["creditId"].as_str().unwrap().to_string();

    // La caja debe haber disminuido en $500.00 (200_000 - 50_000 = 150_000)
    let c = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c["expected_cents"], 150_000);

    // Reembolso del préstamo en efectivo
    add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 50_000,
            method: Some("efectivo".into()),
            note: Some("Devolución de préstamo".into()),
        },
    )
    .expect("devolucion prestamo");

    // Caja vuelve a $200.00
    let c2 = cash_status(&store.conn, &store.device_id).unwrap();
    assert_eq!(c2["expected_cents"], 200_000);

    let detail = credit_detail(&store.conn, &credit_id, now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(detail["status"], "liquidado");
}

#[test]
fn prueba_convergencia_saldo_a_favor_offline() {
    // R46: Si dos equipos sin red abonan de más, la proyección lo acepta y muestra saldo a favor.
    let actor = actor_owner();
    let mut store_pc = Store::open_memory("PC").unwrap();
    let mut store_tel = Store::open_memory("Telefono").unwrap();

    let customer_id = create_test_customer(&actor, &mut store_pc, "Laura");

    // Sincronizar cliente hacia teléfono
    let events = store_pc.export_since(None, 0, 1000).unwrap();
    store_tel.import(&events).unwrap();

    // Crear crédito de $100.00 en PC
    let cred = create_flexible_credit(
        &actor,
        &mut store_pc,
        FlexibleCreditInput {
            customer_id: customer_id.clone(),
            amount_cents: 10_000,
            notes: None,
        },
    )
    .unwrap();
    let credit_id = cred["creditId"].as_str().unwrap().to_string();

    // Sincronizar crédito hacia teléfono
    let events = store_pc.export_since(None, 0, 1000).unwrap();
    store_tel.import(&events).unwrap();

    open_cash(&actor, &mut store_pc, 100_000, "Caja PC").unwrap();
    open_cash(&actor, &mut store_tel, 100_000, "Caja Tel").unwrap();

    // Ambos equipos sin red reciben $60.00 cada uno (total $120.00 sobre deuda de $100.00)
    add_credit_payment(
        &actor,
        &mut store_pc,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 6_000,
            method: Some("efectivo".into()),
            note: Some("Abono en PC".into()),
        },
    )
    .unwrap();

    add_credit_payment(
        &actor,
        &mut store_tel,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 6_000,
            method: Some("efectivo".into()),
            note: Some("Abono en Teléfono".into()),
        },
    )
    .unwrap();

    // Ahora sincronizan entre sí
    let ev_from_pc = store_pc.export_since(None, 0, 1000).unwrap();
    let ev_from_tel = store_tel.export_since(None, 0, 1000).unwrap();

    store_pc.import(&ev_from_tel).unwrap();
    store_tel.import(&ev_from_pc).unwrap();

    // Ambos equipos convergen en saldo a favor de $20.00 (R46)
    for st in [&store_pc, &store_tel] {
        let detail = credit_detail(&st.conn, &credit_id, now_ms())
            .unwrap()
            .unwrap();
        assert_eq!(detail["paid_cents"], 12_000);
        assert_eq!(detail["balance_cents"], -2_000);
        assert_eq!(detail["saldo_a_favor_cents"], 2_000);
        assert_eq!(detail["status"], "saldo_a_favor"); // R46

        let totals = credit_totals(&st.conn, now_ms()).unwrap();
        assert_eq!(totals["total_saldo_a_favor_cents"], 2_000);
    }
}

#[test]
fn prueba_consultas_clientes_estado_de_cuenta_y_antiguedad_de_saldos() {
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();
    open_cash(&actor, &mut store, 50_000, "Fondo").unwrap();
    let customer_id = create_test_customer(&actor, &mut store, "Lupita");

    let cred = create_flexible_credit(
        &actor,
        &mut store,
        FlexibleCreditInput {
            customer_id: customer_id.clone(),
            amount_cents: 10_000,
            notes: Some("Compra despensa".into()),
        },
    )
    .unwrap();
    let credit_id = cred["creditId"].as_str().unwrap();

    // Saldo inicial de 100 pesos
    let list = list_customers(&store.conn, "Lupita").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["balance_cents"], 10_000);

    // Abono de 40 pesos
    add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.to_string(),
            amount_cents: 4_000,
            method: Some("efectivo".into()),
            note: Some("Abono 1".into()),
        },
    )
    .unwrap();

    // Saldo actualizado a 60 pesos
    let list2 = list_customers(&store.conn, "Lupita").unwrap();
    assert_eq!(list2[0]["balance_cents"], 6_000);

    // Estado de cuenta
    let statement = customer_statement(&store.conn, &customer_id).unwrap();
    assert_eq!(statement["totalCreditCents"], 10_000);
    assert_eq!(statement["totalPaidCents"], 4_000);
    assert_eq!(statement["balanceCents"], 6_000);
    let movs = statement["movements"].as_array().unwrap();
    assert_eq!(movs.len(), 2);
    assert_eq!(movs[0]["type"], "credit");
    assert_eq!(movs[1]["type"], "payment");

    // Antigüedad de saldos (aging)
    let aging = credit_aging(&store.conn, now_ms()).unwrap();
    assert_eq!(aging["totalPendingCents"], 6_000);
    assert_eq!(aging["currentCents"], 6_000);
}

// Corrección de T7.7: el cálculo de fecha civil fallaba (desbordamiento) en fechas posteriores a 2027-03.
#[test]
fn la_fecha_iso_desde_milisegundos_es_correcta_en_fechas_limite() {
    use pos_core::ops::credits::today_iso_from_ms;
    assert_eq!(today_iso_from_ms(0), "1970-01-01");
    assert_eq!(today_iso_from_ms(951_782_400_000), "2000-02-29");
    assert_eq!(today_iso_from_ms(1_799_928_000_000), "2027-01-14");
    assert_eq!(today_iso_from_ms(1_804_550_400_000), "2027-03-09");
    assert_eq!(today_iso_from_ms(4_102_444_800_000), "2100-01-01");
}

// Corrección: un cliente sin fiados ni préstamos devolvía saldo NULL y la app no abría (p. ej. clientes importados de Eleventa).
#[test]
fn listar_clientes_sin_fiados_da_saldo_cero_y_no_falla() {
    use pos_core::ops::{upsert_customer, CustomerInput};
    use pos_core::queries::list_customers;
    let now = pos_core::now_ms();
    let owner = Actor::new("usr-owner", "Dueño", Role::Owner, now).with_step_up(now);
    let mut store = Store::open_memory("Tienda").unwrap();
    upsert_customer(
        &owner,
        &mut store,
        CustomerInput {
            name: "Cliente sin deudas".into(),
            phone: Some("5550001111".into()),
            ..CustomerInput::default()
        },
    )
    .unwrap();
    let lista = list_customers(&store.conn, "").unwrap();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0]["balance_cents"], 0);
}

// R40–R46: el estado de cuenta junta créditos, abonos, préstamos y pagos de cualquier época
// Usa los préstamos de la época anterior a propósito: el estado de cuenta debe seguir leyéndolos.
#[test]
#[allow(deprecated)]
fn el_estado_de_cuenta_suma_los_seis_tipos_de_movimiento() {
    use pos_core::ops::loans::{add_loan_payment, add_payment, grant_loan};
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja").unwrap();
    open_cash(&actor, &mut store, 50_000, "Fondo").unwrap();
    let customer_id = create_test_customer(&actor, &mut store, "Lupita");

    let cred = create_flexible_credit(
        &actor,
        &mut store,
        FlexibleCreditInput {
            customer_id: customer_id.clone(),
            amount_cents: 10_000,
            notes: Some("Despensa".into()),
        },
    )
    .unwrap();
    let credit_id = cred["creditId"].as_str().unwrap().to_string();
    add_credit_payment(
        &actor,
        &mut store,
        CreditPaymentInput {
            credit_id: credit_id.clone(),
            amount_cents: 4_000,
            method: Some("efectivo".into()),
            note: Some("Abono 1".into()),
        },
    )
    .unwrap();
    let loan = grant_loan(
        &actor,
        &mut store,
        &customer_id,
        5_000,
        None,
        "Préstamo viejo",
        false,
    )
    .unwrap();
    let loan_id = loan["id"].as_str().unwrap().to_string();
    add_loan_payment(
        &actor,
        &mut store,
        &loan_id,
        1_000,
        "efectivo",
        "Abono préstamo",
        false,
    )
    .unwrap();
    add_payment(
        &actor,
        &mut store,
        &customer_id,
        500,
        "efectivo",
        "Pago suelto",
    )
    .unwrap();

    let st = customer_statement(&store.conn, &customer_id).unwrap();
    assert_eq!(st["name"], "Lupita");
    assert_eq!(st["totalCreditCents"], 15_000); // crédito 10 000 + préstamo 5 000
    assert_eq!(st["totalPaidCents"], 5_500); // 4 000 + 1 000 + 500
    assert_eq!(st["totalAdjustmentsCents"], 0);
    assert_eq!(st["balanceCents"], 9_500);

    let movs = st["movements"].as_array().unwrap();
    let mut tipos: Vec<&str> = movs.iter().map(|m| m["type"].as_str().unwrap()).collect();
    tipos.sort_unstable();
    assert_eq!(
        tipos,
        [
            "credit",
            "loan",
            "loan_payment",
            "payment",
            "payment_legacy"
        ]
    );

    let de = |tipo: &str| movs.iter().find(|m| m["type"] == tipo).unwrap().clone();
    assert_eq!(de("credit")["amountCents"], 10_000);
    assert_eq!(de("credit")["termType"], "flexible");
    assert_eq!(de("payment")["amountCents"], -4_000);
    assert_eq!(de("payment")["creditId"], credit_id.as_str());
    assert_eq!(de("loan")["description"], "Préstamo viejo");
    assert_eq!(de("loan_payment")["amountCents"], -1_000);
    assert_eq!(de("loan_payment")["loanId"], loan_id.as_str());
    assert_eq!(de("payment_legacy")["amountCents"], -500);
    assert_eq!(de("payment_legacy")["note"], "Pago suelto");

    let times: Vec<i64> = movs
        .iter()
        .map(|m| m["createdAt"].as_i64().unwrap())
        .collect();
    assert!(
        times.windows(2).all(|w| w[0] <= w[1]),
        "los movimientos van en orden cronológico"
    );
}

#[test]
fn el_estado_de_cuenta_de_un_cliente_inexistente_da_error_claro() {
    let store = Store::open_memory("Caja").unwrap();
    let err = customer_statement(&store.conn, "no-existe")
        .unwrap_err()
        .to_string();
    assert!(err.contains("Cliente no encontrado"), "{err}");
}

#[test]
fn credito_a_plazos_rechaza_entradas_invalidas_con_motivo() {
    // R42: de 1 a 60 pagos. R43: enganche entre 0 y menos que el total.
    let actor = actor_owner();
    let mut store = Store::open_memory("Caja 1").unwrap();
    let customer_id = create_test_customer(&actor, &mut store, "Don Carlos");
    let mut intentar = |cuotas: u32, frecuencia: Option<&str>, enganche: Option<i64>| {
        create_fixed_credit(
            &actor,
            &mut store,
            FixedCreditInput {
                customer_id: customer_id.clone(),
                total_amount_cents: 15_000,
                installment_count: cuotas,
                frequency: frecuencia.map(Into::into),
                down_payment_cents: enganche,
                item_description: None,
                notes: None,
                first_due_date_ms: None,
                sale_id: None,
            },
        )
        .unwrap_err()
        .to_string()
    };

    assert!(intentar(0, None, None).contains("al menos un pago"));
    assert!(intentar(61, None, None).contains("Máximo 60 pagos"));
    assert!(intentar(3, Some("diaria"), None).contains("Frecuencia desconocida: diaria"));
    assert!(intentar(3, None, Some(-1)).contains("no puede ser negativo"));
    assert!(intentar(3, None, Some(15_000)).contains("venta de contado"));
}
