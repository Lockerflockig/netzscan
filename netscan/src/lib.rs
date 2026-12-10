//! netscan als Bibliothek: dieselben Bausteine nutzen die Kommandozeile (`main.rs`) und die
//! optionale grafische Oberfläche (`netscan-gui`). Aufbau siehe KONZEPT.md.

pub mod cli;
pub mod commands;
pub mod config;
pub mod conflict;
pub mod device;
pub mod expect;
pub mod export;
pub mod filter;
pub mod find;
pub mod free;
pub mod history;
pub mod migrate;
pub mod names;
pub mod ports;
pub mod probe;
pub mod sanitize;
pub mod scan;
pub mod store;
pub mod table;
pub mod tui;
pub mod ui;
pub mod vendor;
pub mod wol;
