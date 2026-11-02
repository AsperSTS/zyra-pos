//! Descubrimiento automático en la red local (mDNS / Bonjour).
//!
//! Cada equipo se anuncia como `_zyra._tcp` con su `device_id` en el TXT.
//! Así el teléfono encuentra la Mac aunque su IP cambie por DHCP, y no hace
//! falta escribir direcciones. El anuncio no basta para confiar: cualquiera
//! puede anunciarse con un id falso, pero sin la clave de sesión no puede
//! leer ni modificar nada.

use std::collections::HashMap;
use std::net::IpAddr;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};

pub const SERVICE_TYPE: &str = "_zyra._tcp.local.";

pub struct Discovery {
    _daemon: ServiceDaemon,
}

/// Anuncia este equipo y avisa cada vez que aparece otro con id conocido.
/// `on_seen` recibe el `device_id` del otro equipo y su dirección `ip:puerto`.
pub fn start(
    device_id: &str,
    short_code: &str,
    port: u16,
    on_seen: impl Fn(String, String) + Send + 'static,
    on_gone: impl Fn(String) + Send + 'static,
) -> Result<Discovery, String> {
    let daemon = ServiceDaemon::new().map_err(|e| format!("No se pudo iniciar mDNS: {e}"))?;

    let instance = format!("Zyra-{short_code}");
    let host = format!("zyra-{short_code}.local.");
    let properties = [("id", device_id), ("v", "2")];
    let info = ServiceInfo::new(SERVICE_TYPE, &instance, &host, (), port, &properties[..])
        .map_err(|e| format!("No se pudo anunciar el equipo: {e}"))?
        .enable_addr_auto();
    daemon
        .register(info)
        .map_err(|e| format!("No se pudo anunciar el equipo: {e}"))?;

    let browser = daemon
        .browse(SERVICE_TYPE)
        .map_err(|e| format!("No se pudo buscar equipos: {e}"))?;
    let own_id = device_id.to_string();
    std::thread::spawn(move || {
        // Nombre completo del anuncio -> id del equipo, para saber quién se fue.
        let mut known: HashMap<String, String> = HashMap::new();
        while let Ok(event) = browser.recv() {
            if let ServiceEvent::ServiceRemoved(_, full_name) = event {
                if let Some(id) = known.remove(&full_name) {
                    on_gone(id);
                }
                continue;
            }
            if let ServiceEvent::ServiceResolved(resolved) = event {
                let Some(id) = resolved.get_property_val_str("id") else {
                    continue;
                };
                if id == own_id {
                    continue;
                }
                known.insert(resolved.get_fullname().to_string(), id.to_string());
                let addresses = resolved.get_addresses();
                // Se prefiere IPv4: es la dirección que el resto de equipos
                // usa en la WiFi y la que se guarda en la base.
                let ip = addresses
                    .iter()
                    .map(|scoped| scoped.to_ip_addr())
                    .find(|ip| matches!(ip, IpAddr::V4(_)))
                    .or_else(|| addresses.iter().map(|scoped| scoped.to_ip_addr()).next());
                if let Some(ip) = ip {
                    on_seen(id.to_string(), format!("{ip}:{}", resolved.get_port()));
                }
            }
        }
    });

    Ok(Discovery { _daemon: daemon })
}
