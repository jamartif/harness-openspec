#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use std::time::Duration;

use harness_agents::{
    detect_all, list_models as detect_models, AgentReport, CliAgentRunner, CliModels, SearchDirs,
};
use harness_app::commands;
use harness_app::runs::RunManager;
use tauri::Manager;

const DETECT_TIMEOUT: Duration = Duration::from_secs(10);
const MODELS_TIMEOUT: Duration = Duration::from_secs(15);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(8);

#[tauri::command]
async fn detect_agents() -> Vec<AgentReport> {
    let dirs = SearchDirs::from_system();
    detect_all(&dirs, DETECT_TIMEOUT).await
}

#[tauri::command]
async fn list_models() -> Vec<CliModels> {
    let dirs = SearchDirs::from_system();
    detect_models(&dirs, MODELS_TIMEOUT).await
}

fn main() {
    let app = match tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            detect_agents,
            list_models,
            commands::tauri_list_projects,
            commands::tauri_pick_folder,
            commands::tauri_add_project,
            commands::tauri_create_project,
            commands::tauri_create_repository,
            commands::tauri_project_branches,
            commands::tauri_suggest_commands,
            commands::tauri_update_project,
            commands::tauri_check_documents,
            commands::tauri_remove_project,
            commands::tauri_list_runs,
            commands::tauri_project_usage,
            commands::tauri_start_drift,
            commands::tauri_cancel_drift,
            commands::tauri_drift_state,
            commands::tauri_get_run,
            commands::tauri_run_events,
            commands::tauri_approval_view,
            commands::tauri_start_run,
            commands::tauri_resume_run,
            commands::tauri_pause_run,
            commands::tauri_decide_run,
            commands::tauri_decide_scope,
            commands::tauri_retry_run,
            commands::tauri_revise_run,
            commands::tauri_dismiss_findings,
            commands::tauri_discard_run,
            commands::tauri_push_targets,
            commands::tauri_push_run,
            commands::tauri_pull_request_draft,
            commands::tauri_create_pull_request,
            commands::tauri_refresh_pull_request,
            commands::tauri_pull_request_comments,
            commands::tauri_start_correction,
            commands::tauri_open_pushed,
            commands::tauri_project_skills,
            commands::tauri_read_skill,
            commands::tauri_activate_skill,
            commands::tauri_deactivate_skill,
            commands::tauri_save_own_skill,
            commands::tauri_import_skill,
            commands::tauri_delete_own_skill,
            commands::tauri_agent_templates,
            commands::tauri_save_agent,
            commands::tauri_delete_agent,
            commands::tauri_work_items_status,
            commands::tauri_connect_work_items,
            commands::tauri_disconnect_work_items,
            commands::tauri_search_work_items,
            commands::tauri_get_work_item,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                window.app_handle().exit(0);
            }
        })
        .build(tauri::generate_context!())
    {
        Ok(app) => app,
        Err(err) => {
            eprintln!("No se pudo iniciar la aplicación: {err}");
            std::process::exit(1);
        }
    };

    let data_dir = match app.path().app_data_dir() {
        Ok(path) => path,
        Err(err) => {
            eprintln!("No se pudo determinar la carpeta de datos de la aplicación: {err}");
            std::process::exit(1);
        }
    };
    let dirs = SearchDirs::from_system();
    let runner = Arc::new(CliAgentRunner::new(dirs.clone()));
    let manager = match RunManager::new(&data_dir, runner, dirs) {
        Ok(manager) => manager,
        Err(err) => {
            eprintln!(
                "No se pudo preparar la carpeta de datos {}: {}",
                data_dir.display(),
                err.message
            );
            std::process::exit(1);
        }
    };

    let delivered = manager.recover();
    if !app.manage(manager.clone()) {
        eprintln!("No se pudo guardar el estado de la aplicación.");
        std::process::exit(1);
    }
    if !delivered.is_empty() {
        let cleaner = manager.clone();
        tauri::async_runtime::spawn(async move {
            cleaner.clean_delivered(delivered).await;
        });
    }

    app.run(move |app_handle, event| match event {
        tauri::RunEvent::Ready => {
            if let Some(manager) = app_handle.try_state::<RunManager>() {
                harness_app::attention::start(app_handle.clone(), manager.inner().clone());
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(manager) = app_handle.try_state::<RunManager>() {
                manager.shutdown(SHUTDOWN_TIMEOUT);
            }
        }
        _ => {}
    });
}
