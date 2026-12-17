mod commands;
mod credentials;
mod database;
mod deployment;
mod error;
mod models;
mod oauth;
mod salesforce;
mod scheduler;
mod state;

use database::Database;
use salesforce::SalesforceService;
use state::AppState;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let database = Database::new(&data_dir.join("relay.db"))?;
            let state = Arc::new(AppState::new(
                database,
                SalesforceService::default(),
                data_dir,
            ));
            app.manage(state.clone());
            scheduler::start(app.handle().clone(), state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_orgs,
            commands::connect_org,
            commands::disconnect_org,
            commands::list_pipelines,
            commands::save_pipeline,
            commands::dashboard_stats,
            commands::list_deployments,
            commands::trigger_deployment,
            commands::approve_deployment,
            commands::rollback_deployment,
            commands::deployment_log,
            commands::create_schedule,
            commands::update_schedule,
            commands::list_schedules,
            commands::cancel_schedule,
            commands::pause_schedule,
            commands::resume_schedule,
            commands::list_metadata,
            commands::compare_orgs,
            commands::tooling_query,
            commands::metadata_groups,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Relay");
}
