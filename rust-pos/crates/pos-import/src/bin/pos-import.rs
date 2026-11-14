//! CLI para importar bases de datos externas a Zyra.
//!
//! Uso:
//! `pos-import eleventa --fdb "<PDVDATA.FDB>" --to "<base nueva.sqlite>" --report "<reporte.txt>"`

use std::env;
use std::path::PathBuf;
use std::process;

use pos_import::eleventa::import_eleventa_with;

fn print_usage() {
    eprintln!("Uso:");
    eprintln!("  pos-import eleventa --fdb <PDVDATA.FDB> --to <base_nueva.sqlite> [--report <reporte.txt>] [--anonimo]");
    eprintln!(
        "  --anonimo: sin nombres de personas ni texto libre (R72), para desarrollo y capturas."
    );
}

fn parse_args(args: &[String]) -> (PathBuf, PathBuf, Option<PathBuf>, bool) {
    let mut fdb: Option<PathBuf> = None;
    let mut to: Option<PathBuf> = None;
    let mut report: Option<PathBuf> = None;
    let mut anonymous = false;
    let mut idx = 2;
    while idx < args.len() {
        match args[idx].as_str() {
            "--fdb" => {
                idx += 1;
                if idx < args.len() {
                    fdb = Some(PathBuf::from(&args[idx]));
                }
            }
            "--to" => {
                idx += 1;
                if idx < args.len() {
                    to = Some(PathBuf::from(&args[idx]));
                }
            }
            "--report" => {
                idx += 1;
                if idx < args.len() {
                    report = Some(PathBuf::from(&args[idx]));
                }
            }
            "--anonimo" => anonymous = true,
            other => {
                eprintln!("Opción no reconocida: {other}");
                print_usage();
                process::exit(1);
            }
        }
        idx += 1;
    }
    match (fdb, to) {
        (Some(f), Some(t)) => (f, t, report, anonymous),
        _ => {
            eprintln!("Error: faltan opciones obligatorias --fdb y --to");
            print_usage();
            process::exit(1);
        }
    }
}

fn main() {
    // nosemgrep: rust.lang.security.args.args
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 || args[1] != "eleventa" {
        print_usage();
        process::exit(1);
    }

    let (fdb_path, to_path, report, anonymous) = parse_args(&args);
    println!(
        "Iniciando importación de {} a {}",
        fdb_path.display(),
        to_path.display()
    );

    let shown = |pct: f32, msg: &str| println!("[{:>3.0}%] {msg}", pct * 100.0);
    let rep = match import_eleventa_with(&fdb_path, &to_path, report.as_ref(), anonymous, shown) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error durante la importación: {e}");
            process::exit(1);
        }
    };

    println!("\n{}", rep.text());
    if !rep.ok() {
        eprintln!("\nAtención: La conciliación detectó diferencias.");
        process::exit(2);
    }
}
