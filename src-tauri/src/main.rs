#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod aab;
mod audit;
mod commands;
mod device_watch;
mod install;
mod process;
mod settings;
mod signature;
mod tools;

use tauri::Manager;

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::Tasks::default())
        .invoke_handler(tauri::generate_handler![
            commands::load_settings,
            commands::set_theme,
            commands::set_signing_mode,
            commands::set_log_directory,
            commands::save_signing,
            commands::validate_signing,
            commands::inspect_bundle,
            commands::audit_bundle,
            commands::cancel_audit,
            commands::cancel_signature,
            commands::cancel_aliases,
            commands::keystore_credentials,
            commands::scan,
            commands::compare_signature,
            commands::list_aliases,
            commands::start_install,
            commands::cancel_install,
            commands::clean_temporary_files,
            commands::write_text_file,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start BundleDock");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            handle.state::<commands::Tasks>().cancel_all();
        }
    });
}
