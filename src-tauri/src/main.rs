#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // Before anything else, because the helper runs as root.
    if let Some(result) = netscope_platform::run_as_helper() {
        return result;
    }
    netscope_lib::run();
    ExitCode::SUCCESS
}
