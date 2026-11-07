//! CLI para importar bases de datos externas a Zyra.
//!
//! Uso:
//! `pos-import eleventa --fdb "<PDVDATA.FDB>" --to "<base nueva.sqlite>" --report "<reporte.txt>"`

use std::env;
use std::path::PathBuf;
use std::process;

use pos_import::import_eleventa_progress;

fn print_usage() {
    eprintln!("Uso:");
    eprintln!("  pos-import eleventa --fdb <PDVDATA.FDB> --to <base_nueva.sqlite> [--report <reporte.txt>]");
}

fn parse_args(args: &[String]) -> (PathBuf, PathBuf, Option<PathBuf>) {
    let mut fdb: Option<PathBuf> = None;
    let mut to: Option<PathBuf> = None;
    let mut report: Option<PathBuf> = None;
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
            other => {
                eprintln!("Opción no reconocida: {other}");
                print_usage();
                process::exit(1);
            }
        }
        idx += 1;
    }
    match (fdb, to) {
        (Some(f), Some(t)) => (f, t, report),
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

    let (fdb_path, to_path, report) = parse_args(&args);
    println!(
        "Iniciando importación de {} a {}",
        fdb_path.display(),
        to_path.display()
    );

    let rep = match import_eleventa_progress(&fdb_path, &to_path, report.as_ref(), |pct, msg| {
        println!("[{:>3.0}%] {msg}", pct * 100.0);
    }) {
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
