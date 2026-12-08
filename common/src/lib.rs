//! Gemeinsame Bausteine für `netscan` und `netscan-probe`.
//!
//! - [`protocol`]: was der Probe an netscan meldet (eine JSON-Zeile pro Ereignis)
//! - [`net4`]: ein kleiner IPv4-Netz-Typ (`192.168.1.0/24`)
//! - [`netinfo`]: Schnittstelle, Adresse, Gateway und ARP-Cache aus `/proc` und `/sys` lesen

pub mod net4;
pub mod netinfo;
pub mod protocol;

pub use net4::Net4;
