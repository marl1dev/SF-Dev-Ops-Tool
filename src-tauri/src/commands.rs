use crate::{
    credentials, deployment,
    models::{
        Comparison, DashboardStats, Deployment, DeploymentRequest, MetadataGroups, Org, Pipeline,
        PipelineInput, Schedule, ScheduleInput, ScheduleStatus,
    },
    oauth::{self, ConnectOrgInput},
    state::AppState,
};
use chrono::Utc;
use std::{str::FromStr, sync::Arc};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn list_orgs(state: State<'_, Arc<AppState>>) -> crate::error::Result<Vec<Org>> {
    state.db.list_orgs()
}

#[tauri::command]
pub async fn connect_org(
    state: State<'_, Arc<AppState>>,
    input: ConnectOrgInput,
) -> crate::error::Result<Org> {
    let (org, credentials_value) = oauth::connect(input).await?;
    credentials::save(&org.id, &credentials_value)?;
    if let Err(error) = state.db.upsert_org(&org) {
        let _ = credentials::delete(&org.id);
        return Err(error);
    }
    Ok(org)
}

#[tauri::command]
pub fn disconnect_org(state: State<'_, Arc<AppState>>, org_id: String) -> crate::error::Result<()> {
    state.db.delete_org(&org_id)?;
    credentials::delete(&org_id)
}

#[tauri::command]
pub fn list_pipelines(state: State<'_, Arc<AppState>>) -> crate::error::Result<Vec<Pipeline>> {
    state.db.list_pipelines()
}

#[tauri::command]
pub fn save_pipeline(
    state: State<'_, Arc<AppState>>,
    pipeline_id: Option<String>,
    input: PipelineInput,
) -> crate::error::Result<()> {
    if input.name.trim().is_empty() || !(2..=10).contains(&input.stages.len()) {
        return Err(crate::error::AppError::Validation(
            "A pipeline needs a name and between 2 and 10 stages".into(),
        ));
    }
    if input
        .stages
        .iter()
        .any(|stage| stage.name.trim().is_empty())
    {
        return Err(crate::error::AppError::Validation(
            "Every pipeline stage needs a name".into(),
        ));
    }
    state.db.save_pipeline(pipeline_id.as_deref(), &input)
}

#[tauri::command]
pub fn dashboard_stats(state: State<'_, Arc<AppState>>) -> crate::error::Result<DashboardStats> {
    state.db.dashboard_stats()
}

#[tauri::command]
pub fn list_deployments(state: State<'_, Arc<AppState>>) -> crate::error::Result<Vec<Deployment>> {
    state.db.list_deployments()
}

#[tauri::command]
pub fn trigger_deployment(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: DeploymentRequest,
) -> crate::error::Result<Deployment> {
    let id = deployment::submit(app, state.inner().clone(), request, None)?;
    state.db.get_deployment(&id)
}

#[tauri::command]
pub fn approve_deployment(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    deployment_id: String,
    approver: String,
    note: String,
) -> crate::error::Result<()> {
    if approver.trim().is_empty() {
        return Err(crate::error::AppError::Validation(
            "Approver name is required".into(),
        ));
    }
    state
        .db
        .approve_deployment(&deployment_id, approver.trim(), note.trim())?;
    let request = state.db.get_deployment_request(&deployment_id)?;
    state.db.update_deployment_status(
        &deployment_id,
        crate::models::DeploymentStatus::Queued,
        None,
    )?;
    deployment::spawn(app, state.inner().clone(), request, deployment_id);
    Ok(())
}

#[tauri::command]
pub async fn rollback_deployment(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    deployment_id: String,
) -> crate::error::Result<String> {
    deployment::rollback(app, state.inner().clone(), &deployment_id).await
}

#[tauri::command]
pub fn deployment_log(
    state: State<'_, Arc<AppState>>,
    deployment_id: String,
) -> crate::error::Result<String> {
    let deployment = state.db.get_deployment(&deployment_id)?;
    let path = deployment.log_path.ok_or_else(|| {
        crate::error::AppError::Validation("No log is available for this deployment".into())
    })?;
    Ok(std::fs::read_to_string(path)?)
}

#[tauri::command]
pub fn create_schedule(
    state: State<'_, Arc<AppState>>,
    input: ScheduleInput,
) -> crate::error::Result<Schedule> {
    validate_schedule(&state, &input)?;
    state.db.create_schedule(&input)
}

#[tauri::command]
pub fn update_schedule(
    state: State<'_, Arc<AppState>>,
    schedule_id: String,
    input: ScheduleInput,
) -> crate::error::Result<Schedule> {
    validate_schedule(&state, &input)?;
    state.db.update_schedule(&schedule_id, &input)
}

fn validate_schedule(state: &AppState, input: &ScheduleInput) -> crate::error::Result<()> {
    deployment::validate_request(state, &input.deployment)?;
    if input.name.trim().is_empty() {
        return Err(crate::error::AppError::Validation(
            "Schedule name is required".into(),
        ));
    }
    chrono_tz::Tz::from_str(&input.timezone)
        .map_err(|_| crate::error::AppError::Validation("Choose a valid IANA time zone".into()))?;
    if input.run_at < Utc::now() - chrono::Duration::minutes(1) {
        return Err(crate::error::AppError::Validation(
            "Choose a future date and time".into(),
        ));
    }
    if input.catch_up_window_seconds.unwrap_or(86_400) < 0
        || input.catch_up_window_seconds.unwrap_or(86_400) > 604_800
    {
        return Err(crate::error::AppError::Validation(
            "Catch-up window must be between 0 seconds and 7 days".into(),
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn list_schedules(state: State<'_, Arc<AppState>>) -> crate::error::Result<Vec<Schedule>> {
    state.db.list_schedules()
}

#[tauri::command]
pub fn cancel_schedule(
    state: State<'_, Arc<AppState>>,
    schedule_id: String,
) -> crate::error::Result<()> {
    state.db.cancel_schedule(&schedule_id)
}

#[tauri::command]
pub fn pause_schedule(
    state: State<'_, Arc<AppState>>,
    schedule_id: String,
) -> crate::error::Result<()> {
    state
        .db
        .set_schedule_status(&schedule_id, ScheduleStatus::Paused, None)
}

#[tauri::command]
pub fn resume_schedule(
    state: State<'_, Arc<AppState>>,
    schedule_id: String,
) -> crate::error::Result<()> {
    let schedule = state.db.get_schedule(&schedule_id)?;
    if schedule.run_at <= Utc::now() {
        return Err(crate::error::AppError::Validation(
            "Edit the run time before resuming this schedule".into(),
        ));
    }
    state
        .db
        .set_schedule_status(&schedule_id, ScheduleStatus::Active, None)
}

#[tauri::command]
pub async fn list_metadata(
    state: State<'_, Arc<AppState>>,
    org_id: String,
    metadata_type: String,
) -> crate::error::Result<Vec<String>> {
    let org = state.db.get_org(&org_id)?;
    state
        .salesforce
        .list_metadata(&state.db, &org, &metadata_type)
        .await
}

#[tauri::command]
pub async fn compare_orgs(
    state: State<'_, Arc<AppState>>,
    source_org_id: String,
    target_org_id: String,
    components: Vec<crate::models::MetadataComponent>,
) -> crate::error::Result<Vec<Comparison>> {
    if source_org_id == target_org_id {
        return Err(crate::error::AppError::Validation(
            "Choose two different orgs".into(),
        ));
    }
    if components.is_empty() {
        return Err(crate::error::AppError::Validation(
            "Select at least one component".into(),
        ));
    }
    let source = state.db.get_org(&source_org_id)?;
    let target = state.db.get_org(&target_org_id)?;
    state
        .salesforce
        .compare(&state.db, &source, &target, &components)
        .await
}

#[tauri::command]
pub async fn tooling_query(
    state: State<'_, Arc<AppState>>,
    org_id: String,
    query: String,
) -> crate::error::Result<serde_json::Value> {
    let org = state.db.get_org(&org_id)?;
    state
        .salesforce
        .tooling_query(&state.db, &org, &query)
        .await
}

#[tauri::command]
pub fn metadata_groups() -> MetadataGroups {
    serde_json::from_value(serde_json::json!({
        "Apex": ["ApexClass", "ApexTrigger", "ApexPage", "ApexComponent"],
        "Automation": ["Flow", "WorkflowRule", "ValidationRule"],
        "User interface": ["LightningComponentBundle", "AuraDefinitionBundle", "FlexiPage", "Layout"],
        "Data model": ["CustomObject", "CustomField", "RecordType"],
        "Security": ["Profile", "PermissionSet", "CustomPermission"]
    })).unwrap_or_default()
}

pub fn emit_refresh(app: &AppHandle) {
    let _ = app.emit("deployments:changed", ());
    let _ = app.emit("schedules:changed", ());
}
