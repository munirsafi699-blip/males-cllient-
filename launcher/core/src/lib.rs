//! Males Client Kern. Nur Standardbibliothek.
//! Alles, was Netzwerk oder Betriebssystem-Dienste braucht, lebt in `src-tauri`
//! und greift über Traits (z. B. `mods::Http`) auf diesen Kern zu.

pub mod auth;
pub mod errors;
pub mod fsutil;
pub mod hash;
pub mod json;
pub mod launch;
pub mod mods;
pub mod profile;
pub mod studio;
pub mod versions;
pub mod zip;
