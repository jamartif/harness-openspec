#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::time::Duration;

use harness_agents::{detect_all, AgentReport, SearchDirs};

const DETECT_TIMEOUT: Duration = Duration::from_secs(10);

#[tauri::command]
async fn detect_agents() -> Vec<AgentReport> {
    let dirs = SearchDirs::from_system();
    detect_all(&dirs, DETECT_TIMEOUT).await
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![detect_agents])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
