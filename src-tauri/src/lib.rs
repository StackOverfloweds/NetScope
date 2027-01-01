mod commands;
mod events;
mod export;
mod network_watcher;
mod state;

use tauri::{Manager, async_runtime};
use tauri_specta::{Builder, ErrorHandlingMode, Event, collect_commands, collect_events};

use state::AppState;

fn ipc() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Throw)
        // Ids and millisecond timestamps stay far below 2^53.
        .dangerously_cast_bigints_to_number()
        .commands(collect_commands![
            commands::get_app_info,
            commands::get_settings,
            commands::update_settings,
            commands::get_network,
            commands::start_scan,
            commands::cancel_scan,
            commands::get_scan_state,
            commands::get_scan_profiles,
            commands::get_scans,
            commands::get_scan_detail,
            commands::get_networks,
            commands::get_devices,
            commands::get_device,
            commands::correct_device,
            commands::get_topology,
            commands::update_topology,
            commands::place_topology_node,
            commands::set_topology_link,
            commands::get_snmp_profiles,
            commands::add_snmp_profile,
            commands::delete_snmp_profile,
            commands::assign_snmp_profile,
            commands::save_export,
        ])
        .events(collect_events![events::SettingsChanged, events::NetworkChanged, events::ScanChanged])
}

pub fn run() {
    let ipc = ipc();
    tauri::Builder::default()
        .invoke_handler(ipc.invoke_handler())
        .setup(move |app| {
            ipc.mount_events(app)?;
            let handle = app.handle().clone();
            let paths = app.path();
            let state = async_runtime::block_on(AppState::initialize(
                &paths.app_data_dir()?,
                &paths.app_log_dir()?,
                move |scan| {
                    if let Err(error) = events::ScanChanged(scan.clone()).emit(&handle) {
                        tracing::warn!(%error, "scan progress could not be sent to the UI");
                    }
                },
            ));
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
