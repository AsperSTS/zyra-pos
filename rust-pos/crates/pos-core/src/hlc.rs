//! Reloj híbrido lógico (HLC).
//!
//! La hora de pared puede saltar hacia atrás (cambio de zona, batería, NTP).
//! El HLC garantiza un orden total entre eventos de distintos dispositivos sin
//! confiar en esa hora: `(milisegundos, contador, dispositivo)`.
//!
//! Se codifica con ancho fijo para que el orden lexicográfico coincida con el
//! orden lógico. Eso permite ordenar eventos en SQL sin funciones especiales.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Hlc {
    pub wall: i64,
    pub counter: u32,
    pub device: String,
}

impl Hlc {
    pub fn zero(device: &str) -> Self {
        Self {
            wall: 0,
            counter: 0,
            device: device.to_string(),
        }
    }

    pub fn encode(&self) -> String {
        format!("{:013}:{:06}:{}", self.wall, self.counter, self.device)
    }

    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.splitn(3, ':');
        let wall = parts.next()?.parse::<i64>().ok()?;
        let counter = parts.next()?.parse::<u32>().ok()?;
        let device = parts.next()?.to_string();
        Some(Self {
            wall,
            counter,
            device,
        })
    }

    /// Emite un evento local.
    pub fn tick(&mut self, now_ms: i64) -> String {
        if now_ms > self.wall {
            self.wall = now_ms;
            self.counter = 0;
        } else {
            self.counter = self.counter.saturating_add(1);
        }
        self.encode()
    }

    /// Incorpora el reloj de un evento remoto antes de aplicar el siguiente.
    pub fn observe(&mut self, remote: &str, now_ms: i64) {
        let Some(remote) = Self::parse(remote) else {
            return;
        };
        let wall = now_ms.max(self.wall).max(remote.wall);
        let counter = if wall == self.wall && wall == remote.wall {
            self.counter.max(remote.counter).saturating_add(1)
        } else if wall == self.wall {
            self.counter.saturating_add(1)
        } else if wall == remote.wall {
            remote.counter.saturating_add(1)
        } else {
            0
        };
        self.wall = wall;
        self.counter = counter;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avanza_aunque_el_reloj_vaya_hacia_atras() {
        let mut hlc = Hlc::zero("a");
        let first = hlc.tick(1_000);
        let second = hlc.tick(900);
        assert!(second > first);
    }

    #[test]
    fn conserva_el_orden_lexicografico() {
        let mut hlc = Hlc::zero("a");
        let mut previous = String::new();
        for _ in 0..20 {
            let current = hlc.tick(1_000);
            assert!(current > previous);
            previous = current;
        }
    }

    #[test]
    fn observa_relojes_remotos() {
        let mut a = Hlc::zero("a");
        let mut b = Hlc::zero("b");
        let remote = b.tick(5_000);
        a.observe(&remote, 1_000);
        let next = a.tick(1_000);
        assert!(next > b.encode());
    }
}
