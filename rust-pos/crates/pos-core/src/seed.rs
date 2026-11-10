//! Datos de demostración para probar la app sin capturar el catálogo.

use crate::error::Result;
use crate::ops::{upsert_customer, upsert_product, BarcodeInput, CustomerInput, ProductInput};
use crate::store::Store;

struct DemoProduct {
    name: &'static str,
    barcode: &'static str,
    category: &'static str,
    price: i64,
    cost: i64,
    stock: i64,
    extra: &'static [&'static str],
}

const PRODUCTS: &[DemoProduct] = &[
    DemoProduct {
        name: "SABRITAS ORIGINAL 45G",
        barcode: "7501011111111",
        category: "Botanas",
        price: 1800,
        cost: 1300,
        stock: 24,
        extra: &[],
    },
    DemoProduct {
        name: "COCA-COLA 600 ML",
        barcode: "7501055300013",
        category: "Bebidas",
        price: 2200,
        cost: 1600,
        stock: 18,
        extra: &["7501055300020"],
    },
    DemoProduct {
        name: "AGUA BONAFONT 1 L",
        barcode: "7501086801014",
        category: "Bebidas",
        price: 1500,
        cost: 900,
        stock: 20,
        extra: &[],
    },
    DemoProduct {
        name: "CHOCOLATE CARLOS V",
        barcode: "7501055363513",
        category: "Dulces",
        price: 1200,
        cost: 800,
        stock: 30,
        extra: &[],
    },
    DemoProduct {
        name: "PALETA PAYASO",
        barcode: "7501011122334",
        category: "Dulces",
        price: 1500,
        cost: 1000,
        stock: 25,
        extra: &[],
    },
    DemoProduct {
        name: "CHICLES TRIDENT",
        barcode: "7501011133445",
        category: "Dulces",
        price: 1000,
        cost: 650,
        stock: 40,
        extra: &[],
    },
    DemoProduct {
        name: "CUADERNO PROFESIONAL",
        barcode: "7501234500011",
        category: "Papelería",
        price: 4500,
        cost: 3000,
        stock: 15,
        extra: &[],
    },
    DemoProduct {
        name: "LÁPIZ MIRADO",
        barcode: "7501234500028",
        category: "Papelería",
        price: 800,
        cost: 450,
        stock: 50,
        extra: &[],
    },
    DemoProduct {
        name: "GOMA PELIKAN",
        barcode: "7501234500035",
        category: "Papelería",
        price: 600,
        cost: 300,
        stock: 40,
        extra: &[],
    },
    DemoProduct {
        name: "SACAPUNTAS",
        barcode: "7501234500042",
        category: "Papelería",
        price: 500,
        cost: 250,
        stock: 35,
        extra: &[],
    },
    DemoProduct {
        name: "REGLA 30 CM",
        barcode: "7501234500059",
        category: "Papelería",
        price: 700,
        cost: 350,
        stock: 20,
        extra: &[],
    },
    DemoProduct {
        name: "PAPEL REGALO",
        barcode: "7501234500066",
        category: "Regalos",
        price: 2500,
        cost: 1500,
        stock: 12,
        extra: &[],
    },
    DemoProduct {
        name: "PELUCHE OSITO",
        barcode: "7501234500073",
        category: "Regalos",
        price: 12000,
        cost: 7500,
        stock: 6,
        extra: &[],
    },
    DemoProduct {
        name: "CARRITO HOT WHEELS",
        barcode: "7501234500080",
        category: "Juguetes",
        price: 3500,
        cost: 2200,
        stock: 10,
        extra: &["7501234500081", "7501234500082"],
    },
    DemoProduct {
        name: "FIGURA DE ACCIÓN",
        barcode: "7501234500097",
        category: "Juguetes",
        price: 18000,
        cost: 12000,
        stock: 4,
        extra: &[],
    },
    DemoProduct {
        name: "GLOBO METALIZADO",
        barcode: "7501234500103",
        category: "Fiestas",
        price: 1500,
        cost: 700,
        stock: 30,
        extra: &[],
    },
    DemoProduct {
        name: "VELADORA",
        barcode: "7501234500110",
        category: "Hogar",
        price: 2000,
        cost: 1200,
        stock: 14,
        extra: &[],
    },
    DemoProduct {
        name: "PILAS AA PAR",
        barcode: "7501234500127",
        category: "Hogar",
        price: 3500,
        cost: 2200,
        stock: 16,
        extra: &[],
    },
    DemoProduct {
        name: "AUDÍFONOS",
        barcode: "7501234500134",
        category: "Electrónica",
        price: 9900,
        cost: 6000,
        stock: 8,
        extra: &[],
    },
    DemoProduct {
        name: "CABLE USB-C",
        barcode: "7501234500141",
        category: "Electrónica",
        price: 7900,
        cost: 4500,
        stock: 9,
        extra: &[],
    },
    DemoProduct {
        name: "DULCE DE TAMARINDO",
        barcode: "7501234500158",
        category: "Dulces",
        price: 500,
        cost: 250,
        stock: 60,
        extra: &[],
    },
    DemoProduct {
        name: "AGUA MINERAL",
        barcode: "7501234500165",
        category: "Bebidas",
        price: 1800,
        cost: 1100,
        stock: 22,
        extra: &[],
    },
];

fn seed_products(actor: &crate::auth::Actor, store: &mut Store) -> Result<()> {
    for product in PRODUCTS {
        let extras = product
            .extra
            .iter()
            .map(|barcode| BarcodeInput {
                barcode: barcode.to_string(),
                label: "empaque alterno".to_string(),
            })
            .collect();

        upsert_product(
            actor,
            store,
            ProductInput {
                id: None,
                barcode: Some(product.barcode.to_string()),
                internal_code: None,
                name: product.name.to_string(),
                category: Some(product.category.to_string()),
                price_cents: product.price,
                cost_cents: Some(product.cost),
                unit: Some("PIEZA".to_string()),
                stock_min_milli: Some(5000),
                active: Some(true),
                barcodes: Some(extras),
                initial_stock_milli: Some(product.stock * 1000),
                sat_key: None,
                sat_unit: None,
            },
        )?;
    }
    Ok(())
}

fn seed_customers(actor: &crate::auth::Actor, store: &mut Store) -> Result<()> {
    for (name, phone) in [
        ("MARÍA LÓPEZ", "555 123 4567"),
        ("JUAN PÉREZ", "555 987 6543"),
        ("DOÑA ROSA", "555 222 3344"),
    ] {
        upsert_customer(
            actor,
            store,
            CustomerInput {
                id: None,
                name: name.to_string(),
                phone: Some(phone.to_string()),
                note: Some("Cliente de la prueba".to_string()),
                tax_id: None,
                tax_name: None,
                tax_zip: None,
                tax_regime: None,
            },
        )?;
    }
    Ok(())
}

pub fn seed_demo(store: &mut Store) -> Result<usize> {
    let existing: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))?;
    if existing > 0 {
        return Ok(0);
    }

    let actor = crate::auth::Actor::system();

    seed_products(&actor, store)?;
    seed_customers(&actor, store)?;

    Ok(PRODUCTS.len())
}
