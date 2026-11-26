mod commands;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::Manager;
use wb_core::{Clock, CoreError, Store, SystemClock};

/// The native path is resolved in setup; tests inject their own directory and clock.
fn application<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
    data_dir: Option<PathBuf>,
    clock: Box<dyn Clock>,
) -> tauri::Builder<R> {
    builder
        .invoke_handler(tauri::generate_handler![
            commands::list_projects,
            commands::get_project,
            commands::create_project,
            commands::update_project,
            commands::add_checkpoint,
            commands::list_events,
            commands::get_ui_state,
            commands::set_ui_state,
        ])
        .setup(move |app| {
            let data_dir = match data_dir {
                Some(directory) => directory,
                None => app.path().app_data_dir().map_err(|_| CoreError::Storage)?,
            };
            let store = Store::open(&data_dir.join("workbench.sqlite3"), clock)?;
            app.manage(Mutex::new(store));
            Ok(())
        })
}

#[cfg(test)]
mod tests;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    application(tauri::Builder::default(), None, Box::new(SystemClock))
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
