//! Reloj inyectable para el núcleo de Zyra.
//!
//! Permite desacoplar el tiempo de pared (`SystemClock`) de las pruebas
//! (`FixedClock`), facilitando simular relojes congelados o que avanzan
//! determinísticamente (R49, R50).

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

#[derive(Debug)]
pub struct FixedClock {
    now: AtomicI64,
}

impl FixedClock {
    pub fn new(initial_ms: i64) -> Self {
        Self {
            now: AtomicI64::new(initial_ms),
        }
    }

    pub fn set(&self, ms: i64) {
        self.now.store(ms, Ordering::SeqCst);
    }

    pub fn advance(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        self.now.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloj_fijo_avanza_correctamente() {
        let clock = FixedClock::new(1000);
        assert_eq!(clock.now_ms(), 1000);
        clock.advance(500);
        assert_eq!(clock.now_ms(), 1500);
        clock.set(2000);
        assert_eq!(clock.now_ms(), 2000);
    }

    #[test]
    fn reloj_del_sistema_devuelve_tiempo_positivo() {
        let clock = SystemClock;
        assert!(clock.now_ms() > 0);
    }
}
