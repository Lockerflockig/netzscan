//! netscan-gui – die optionale grafische Oberfläche für netscan (Tauri 2 + Vue).
//!
//! Die Rust-Seite ist dünn: sie ruft dieselbe Bibliothek wie die Kommandozeile auf
//! (`netscan::scan`, `netscan::store`, …). Gescannt wird wie dort (Linux: über `netscan-probe`,
//! Windows: per `SendARP`); die Oberfläche selbst läuft ohne Sonderrechte.

// Unter Windows ohne zusätzliches Konsolenfenster starten (nur im Release-Build).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod dto;
mod glass;

fn main() {
    tauri::Builder::default()
        .manage(commands::AppState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            commands::expected,
            commands::expect_add,
            commands::expect_remove,
            commands::expect_confirm,
            commands::free_ips,
            commands::export_data,
            commands::import_data,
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
            glass::set_glass,
        ])
        .run(tauri::generate_context!())
        .expect("netscan-gui could not start");
}
