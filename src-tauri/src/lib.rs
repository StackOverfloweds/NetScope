mod commands;
mod events;
mod network_watcher;
mod state;

use tauri::{Manager, async_runtime};
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

use state::AppState;

fn ipc() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Throw)
        .commands(collect_commands![
            commands::get_app_info,
            commands::get_settings,
            commands::update_settings,
            commands::get_network,
        ])
        .events(collect_events![events::SettingsChanged, events::NetworkChanged])
}

pub fn run() {
    let ipc = ipc();
    tauri::Builder::default()
        .invoke_handler(ipc.invoke_handler())
        .setup(move |app| {
            ipc.mount_events(app)?;
            let paths = app.path();
            let state =
                async_runtime::block_on(AppState::initialize(&paths.app_data_dir()?, &paths.app_log_dir()?));
            app.manage(state);
            network_watcher::start(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("NetScope could not start its window");
}

#[cfg(test)]
mod tests {
    /// Rewrites the generated TypeScript contract; CI fails if that changes the committed file.
    #[test]
    fn export_bindings() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/types/bindings.ts");
        super::ipc().export(specta_typescript::Typescript::default(), path).expect("bindings should export");
    }
}
