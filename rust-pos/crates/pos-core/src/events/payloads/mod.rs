//! Cargas útiles (payloads) fuertemente tipadas para eventos de Zyra v2.
//!
//! Reglas de serialización:
//! - NUNCA usar `deny_unknown_fields` para permitir evolución hacia adelante sin romper réplicas.
//! - Dinero siempre en `Cents`.
//! - Cantidades siempre en `Milli`.

mod cash;
mod catalog;
mod credit;
mod orders;
mod promos;
mod sales;
mod schema;
mod stock;
mod system;
mod users;

pub use cash::*;
pub use catalog::*;
pub use credit::*;
pub use orders::*;
pub use promos::*;
pub use sales::*;
pub use schema::*;
pub use stock::*;
pub use system::*;
pub use users::*;
