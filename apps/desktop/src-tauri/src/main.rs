#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use reforged_app::Service;
use serde_json::Value;
use tauri::{AppHandle, State};

/// The only door between the window and the engine.
#[tauri::command]
async fn call(
    app: AppHandle,
    service: State<'_, Arc<Service>>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    // CI sets this to check that the installed app starts and its window can reach the engine.
    let smoke = method == "settings" && std::env::var_os("FILEFORGE_SMOKE").is_some();
    let service = service.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || service.call(&method, &params))
        .await
        .map_err(|e| e.to_string())?;
    if smoke && result.is_ok() {
        println!("SMOKE: PASS");
        app.exit(0);
    }
    result
}

fn main() {
    // The app never runs as administrator; privileged actions go through the helper.
    #[cfg(unix)]
    if rustix::process::geteuid().is_root() {
        eprintln!("Do not run FileForge Reforged as root.");
        std::process::exit(1);
    }
    let service = match Service::system() {
        Ok(service) => Arc::new(service),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(service)
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("the window could not be created");
}
