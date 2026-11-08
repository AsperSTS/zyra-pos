//! Diagnóstico de compatibilidad del equipo (T4.8, B22). Mide lo que puede con la biblioteca estándar y
//! las herramientas del sistema. Lo que no se puede medir se reporta como "no medido": nunca se inventa un valor.

use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

const MIN_RAM_MB: u64 = 2048;
const WARN_RAM_MB: u64 = 4096;
const MIN_DISK_MB: u64 = 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompatCheck {
    pub id: String,
    pub label: String,
    pub value: String,
    pub status: String, // "ok" | "aviso" | "bloquea"
    pub message: String,
    pub action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatReport {
    pub timestamp: i64,
    pub os_name: String,
    pub os_version: String,
    /// `None` si no se pudo medir en este sistema.
    pub ram_mb: Option<u64>,
    /// `None` si no se pudo medir en este sistema.
    pub disk_free_mb: Option<u64>,
    pub port_available: bool,
    pub has_gpu_acceleration: bool,
    pub checks: Vec<CompatCheck>,
    pub overall_status: String,
    pub recommend_light_mode: bool,
}

fn check(id: &str, label: &str, value: String, status: &str, message: &str) -> CompatCheck {
    CompatCheck {
        id: id.to_string(),
        label: label.to_string(),
        value,
        status: status.to_string(),
        message: message.to_string(),
        action: None,
    }
}

// ── Lecturas del sistema ─────────────────────────────────────────────────────────────────────

/// Salida de un comando como texto, o `None` si no existe o falla.
fn run(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `MemTotal` de `/proc/meminfo` (Linux y Android), en MB.
#[cfg_attr(not(test), allow(dead_code))] // según el sistema, algunas lecturas no se usan
pub(crate) fn parse_meminfo(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024)
}

/// Un número de bytes escrito en una línea (macOS `sysctl`, PowerShell), en MB.
#[cfg_attr(not(test), allow(dead_code))] // según el sistema, algunas lecturas no se usan
pub(crate) fn parse_bytes_as_mb(text: &str) -> Option<u64> {
    let bytes: u64 = text.trim().parse().ok()?;
    Some(bytes / (1024 * 1024))
}

/// Columna "Available" (KB) de `df -Pk`, en MB.
#[cfg_attr(not(test), allow(dead_code))] // según el sistema, algunas lecturas no se usan
pub(crate) fn parse_df_available_mb(text: &str) -> Option<u64> {
    let line = text.lines().rev().find(|l| !l.trim().is_empty())?;
    let kb: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb / 1024)
}

fn total_ram_mb() -> Option<u64> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|t| parse_meminfo(&t))
    }
    #[cfg(target_os = "macos")]
    {
        run("sysctl", &["-n", "hw.memsize"]).and_then(|t| parse_bytes_as_mb(&t))
    }
    #[cfg(windows)]
    {
        run(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
            ],
        )
        .and_then(|t| parse_bytes_as_mb(&t))
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        windows
    )))]
    {
        // iOS no permite leer la memoria desde la app: se reporta como no medida.
        None
    }
}

fn free_disk_mb(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        run("df", &["-Pk", &dir.to_string_lossy()]).and_then(|t| parse_df_available_mb(&t))
    }
    #[cfg(windows)]
    {
        let drive = dir.to_string_lossy().chars().next()?;
        let script = format!("(Get-PSDrive -Name {drive}).Free");
        run("powershell", &["-NoProfile", "-Command", &script]).and_then(|t| parse_bytes_as_mb(&t))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        None
    }
}

// ── Verificaciones ───────────────────────────────────────────────────────────────────────────

fn ram_check(ram_mb: Option<u64>) -> CompatCheck {
    match ram_mb {
        None => check(
            "ram",
            "Memoria RAM",
            "No medida".into(),
            "aviso",
            "No se pudo medir la memoria de este equipo.",
        ),
        Some(mb) if mb < MIN_RAM_MB => check(
            "ram",
            "Memoria RAM",
            format!("{mb} MB"),
            "bloquea",
            "Memoria RAM insuficiente. Se requiere mínimo 2 GB para operar.",
        ),
        Some(mb) if mb < WARN_RAM_MB => check(
            "ram",
            "Memoria RAM",
            format!("{mb} MB"),
            "aviso",
            "Memoria justa. Se recomienda cerrar otras aplicaciones.",
        ),
        Some(mb) => check(
            "ram",
            "Memoria RAM",
            format!("{mb} MB"),
            "ok",
            "Memoria RAM adecuada para alto volumen de transacciones.",
        ),
    }
}

fn disk_check(disk_mb: Option<u64>) -> CompatCheck {
    match disk_mb {
        None => check(
            "disk",
            "Espacio en disco",
            "No medido".into(),
            "aviso",
            "No se pudo medir el espacio libre.",
        ),
        Some(mb) if mb < MIN_DISK_MB => check(
            "disk",
            "Espacio en disco",
            format!("{mb} MB libres"),
            "bloquea",
            "Espacio en disco insuficiente (< 1 GB libre).",
        ),
        Some(mb) => check(
            "disk",
            "Espacio en disco",
            format!("{mb} MB libres"),
            "ok",
            "Espacio suficiente para eventos y respaldos locales.",
        ),
    }
}

/// El puerto ocupado no es un error: normalmente lo tiene esta misma app escuchando.
fn port_check(port: u16, available: bool) -> CompatCheck {
    let value = if available {
        "Libre"
    } else {
        "En uso (probablemente por la app)"
    };
    check(
        &format!("port_{port}"),
        &format!("Puerto TCP {port} (sincronización)"),
        value.to_string(),
        "ok",
        "El canal de sincronización usa la red local.",
    )
}

/// No hay forma portable de detectar la GPU con la biblioteca estándar.
fn gpu_check() -> CompatCheck {
    check(
        "gpu",
        "Gráficos y aceleración",
        "No detectado".into(),
        "ok",
        "No se detecta la GPU. Se recomienda el modo ligero (sin sombras ni animaciones largas) por seguridad.",
    )
}

/// El peor estado entre las verificaciones: "bloquea" > "aviso" > "ok".
fn overall(checks: &[CompatCheck]) -> &'static str {
    if checks.iter().any(|c| c.status == "bloquea") {
        "bloquea"
    } else if checks.iter().any(|c| c.status == "aviso") {
        "aviso"
    } else {
        "ok"
    }
}

/// Arma el reporte midiendo este equipo. `data_dir` es la carpeta donde se guardan los datos.
pub fn generate_compat_report(data_dir: &Path, port: u16) -> CompatReport {
    let ram_mb = total_ram_mb();
    let disk_free_mb = free_disk_mb(data_dir);
    let port_available = TcpListener::bind(("127.0.0.1", port)).is_ok();
    let os_name = std::env::consts::OS.to_string();

    let checks = vec![
        check(
            "os",
            "Sistema operativo",
            format!("{os_name} ({})", std::env::consts::FAMILY),
            "ok",
            "Plataforma soportada para el punto de venta.",
        ),
        ram_check(ram_mb),
        disk_check(disk_free_mb),
        port_check(port, port_available),
        gpu_check(),
    ];
    CompatReport {
        timestamp: pos_core::now_ms(),
        os_name,
        os_version: std::env::consts::ARCH.to_string(),
        ram_mb,
        disk_free_mb,
        port_available,
        has_gpu_acceleration: false,
        overall_status: overall(&checks).to_string(),
        checks,
        recommend_light_mode: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_la_memoria_total_de_proc_meminfo() {
        let texto = "MemTotal:        8123456 kB\nMemFree:          123456 kB\n";
        assert_eq!(parse_meminfo(texto), Some(7933));
        assert_eq!(parse_meminfo("nada"), None);
    }

    #[test]
    fn convierte_bytes_a_megabytes() {
        assert_eq!(parse_bytes_as_mb("17179869184\n"), Some(16384));
        assert_eq!(parse_bytes_as_mb("no es un número"), None);
    }

    #[test]
    fn lee_el_espacio_libre_de_df() {
        let salida = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s1 482797652 356444148 98606108 79% /\n";
        assert_eq!(parse_df_available_mb(salida), Some(96295));
        assert_eq!(parse_df_available_mb(""), None);
    }

    // B22: el diagnóstico debe avisar de un equipo que no cumple
    #[test]
    fn poca_memoria_o_disco_bloquea_y_lo_justo_avisa() {
        assert_eq!(ram_check(Some(1024)).status, "bloquea");
        assert_eq!(ram_check(Some(3000)).status, "aviso");
        assert_eq!(ram_check(Some(8192)).status, "ok");
        assert_eq!(disk_check(Some(500)).status, "bloquea");
        assert_eq!(disk_check(Some(5000)).status, "ok");
    }

    #[test]
    fn lo_que_no_se_puede_medir_es_aviso_y_no_un_valor_inventado() {
        let ram = ram_check(None);
        assert_eq!(ram.status, "aviso");
        assert_eq!(ram.value, "No medida");
        assert_eq!(disk_check(None).status, "aviso");
    }

    #[test]
    fn el_estado_general_es_el_peor_de_las_verificaciones() {
        let ok = vec![check("a", "A", String::new(), "ok", "")];
        let aviso = vec![
            check("a", "A", String::new(), "ok", ""),
            check("b", "B", String::new(), "aviso", ""),
        ];
        let bloquea = vec![
            check("b", "B", String::new(), "aviso", ""),
            check("c", "C", String::new(), "bloquea", ""),
        ];
        assert_eq!(overall(&ok), "ok");
        assert_eq!(overall(&aviso), "aviso");
        assert_eq!(overall(&bloquea), "bloquea");
    }

    #[test]
    fn el_reporte_mide_este_equipo_y_trae_todas_las_verificaciones() {
        let report = generate_compat_report(Path::new(env!("CARGO_MANIFEST_DIR")), 0);
        let ids: Vec<&str> = report.checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["os", "ram", "disk", "port_0", "gpu"]);
        assert!(report.recommend_light_mode);
        // En los equipos de desarrollo (macOS y Linux) la memoria sí se puede medir.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        assert!(report.ram_mb.is_some_and(|mb| mb > 0));
    }
}
