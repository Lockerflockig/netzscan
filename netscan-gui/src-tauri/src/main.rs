//! netscan-gui – die optionale grafische Oberfläche für netscan (Tauri 2 + Vue).
//!
//! Die Rust-Seite ist dünn: sie ruft dieselbe Bibliothek wie die Kommandozeile auf
//! (`netscan::scan`, `netscan::store`, …). Gescannt wird wie dort über `netscan-probe`;
//! die Oberfläche selbst läuft ohne Sonderrechte.

mod commands;
mod dto;

fn main() {
    tauri::Builder::default()
        .manage(commands::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::overview,
            commands::devices,
            commands::filter_keys,
            commands::saved_filters,
            commands::scan,
            commands::cancel_scan,
            commands::history_list,
            commands::history_snapshot,
            commands::compare,
            commands::set_alias,
            commands::set_ignored,
            commands::set_skip,
            commands::rename_network,
            commands::wake,
            commands::port_categories,
            commands::save_port_categories,
            commands::scan_ports,
            commands::cancel_ports,
            commands::info,
        ])
        .run(tauri::generate_context!())
        .expect("netscan-gui could not start");
}
