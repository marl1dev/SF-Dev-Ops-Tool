use crate::{
    error::{AppError, Result},
    models::{DeploymentRequest, DeploymentStatus},
    state::AppState,
};
use serde::Serialize;
use std::{path::Path, sync::Arc};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

#[derive(Clone, Serialize)]
pub struct DeploymentProgress {
    pub id: String,
    pub status: DeploymentStatus,
    pub message: String,
}

pub fn submit(
    app: AppHandle,
    state: Arc<AppState>,
    request: DeploymentRequest,
    schedule_id: Option<String>,
) -> Result<String> {
    validate_request(&state, &request)?;
    let requires_approval = match request.pipeline_id.as_deref() {
        Some(pipeline_id) => state
            .db
            .stage_requires_approval(pipeline_id, &request.target_org_id)?,
        None => false,
    };
    let initial_status = if requires_approval {
        DeploymentStatus::AwaitingApproval
    } else {
        DeploymentStatus::Queued
    };
    let id = state
        .db
        .insert_deployment(&request, schedule_id.as_deref(), initial_status)?;
    if requires_approval {
        state.db.create_approval(&id)?;
        progress(&app, &id, initial_status, "Waiting for approval");
    } else {
        spawn(app, state, request, id.clone());
    }
    Ok(id)
}

pub fn spawn(app: AppHandle, state: Arc<AppState>, request: DeploymentRequest, id: String) {
    tauri::async_runtime::spawn(async move {
        if let Err(error) = execute(app.clone(), state.clone(), request, id.clone()).await {
            let message = error.to_string();
            let _ =
                state
                    .db
                    .update_deployment_status(&id, DeploymentStatus::Failed, Some(&message));
            progress(&app, &id, DeploymentStatus::Failed, &message);
            notify(&app, "Deployment failed", &message);
        }
        let _ = app.emit("deployments:changed", ());
    });
}

async fn execute(
    app: AppHandle,
    state: Arc<AppState>,
    request: DeploymentRequest,
    id: String,
) -> Result<()> {
    let source = state.db.get_org(&request.source_org_id)?;
    let target = state.db.get_org(&request.target_org_id)?;
    let logs_dir = state.data_dir.join("logs");
    std::fs::create_dir_all(&logs_dir)?;
    let log_path = logs_dir.join(format!("{id}.log"));
    append_log(
        &log_path,
        &format!("Deployment {id}\n{}\n", request.description),
    )
    .await?;
    state
        .db
        .set_deployment_artifacts(&id, &log_path.to_string_lossy(), None, None)?;

    state
        .db
        .update_deployment_status(&id, DeploymentStatus::Retrieving, None)?;
    progress(
        &app,
        &id,
        DeploymentStatus::Retrieving,
        &format!(
            "Retrieving {} components from {}",
            request.components.len(),
            source.name
        ),
    );
    let workspace = tempfile::tempdir()?;
    let source_dir = workspace.path().join("source");
    let retrieved = state
        .salesforce
        .retrieve(
            &state.db,
            &source,
            workspace.path(),
            &source_dir,
            &request.components,
        )
        .await?;
    append_json_log(&log_path, "Source retrieve", &retrieved).await?;

    let rollback_dir = state.data_dir.join("rollbacks").join(&id);
    if !request.check_only {
        state
            .db
            .update_deployment_status(&id, DeploymentStatus::Snapshotting, None)?;
        progress(
            &app,
            &id,
            DeploymentStatus::Snapshotting,
            "Capturing target rollback snapshot",
        );
        let snapshot = state
            .salesforce
            .retrieve(
                &state.db,
                &target,
                workspace.path(),
                &rollback_dir,
                &request.components,
            )
            .await?;
        append_json_log(&log_path, "Target snapshot", &snapshot).await?;
    }

    state
        .db
        .update_deployment_status(&id, DeploymentStatus::Deploying, None)?;
    progress(
        &app,
        &id,
        DeploymentStatus::Deploying,
        &format!(
            "{} on {}",
            if request.check_only {
                "Validating"
            } else {
                "Deploying"
            },
            target.name
        ),
    );
    let job_id = state
        .salesforce
        .deploy(
            &state.db,
            &target,
            &source_dir,
            request.test_level,
            &request.specified_tests,
            request.check_only,
        )
        .await?;
    state.db.set_deployment_artifacts(
        &id,
        &log_path.to_string_lossy(),
        Some(&rollback_dir.to_string_lossy()),
        Some(&job_id),
    )?;
    let result = state
        .salesforce
        .wait_for_deploy(&state.db, &target, &job_id)
        .await?;
    append_json_log(&log_path, "Salesforce deployment result", &result).await?;
    state
        .db
        .update_deployment_status(&id, DeploymentStatus::Succeeded, None)?;
    let message = if request.check_only {
        "Validation succeeded"
    } else {
        "Deployment succeeded"
    };
    progress(&app, &id, DeploymentStatus::Succeeded, message);
    notify(&app, message, &format!("{} → {}", source.name, target.name));
    Ok(())
}

pub async fn rollback(app: AppHandle, state: Arc<AppState>, original_id: &str) -> Result<String> {
    let original_id = original_id.to_string();
    let original = state.db.get_deployment(&original_id)?;
    let rollback_path = original.rollback_path.filter(|path| !path.is_empty() && Path::new(path).exists())
        .ok_or_else(|| AppError::Validation("No rollback snapshot is available. Validation-only deployments and deployments without a target snapshot cannot be rolled back.".into()))?;
    let target = state.db.get_org(&original.target_org_id)?;
    let request = DeploymentRequest {
        source_org_id: original.target_org_id.clone(),
        target_org_id: original.target_org_id.clone(),
        pipeline_id: None,
        description: format!("Rollback of {}", original.description),
        components: original.components.clone(),
        test_level: original.test_level,
        specified_tests: original.specified_tests.clone(),
        check_only: false,
    };
    let id = state
        .db
        .insert_deployment(&request, None, DeploymentStatus::Deploying)?;
    let app_clone = app.clone();
    let state_clone = state.clone();
    let id_clone = id.clone();
    tauri::async_runtime::spawn(async move {
        let result: Result<()> = async {
            let log_path = state_clone
                .data_dir
                .join("logs")
                .join(format!("{id_clone}.log"));
            std::fs::create_dir_all(log_path.parent().unwrap())?;
            append_log(
                &log_path,
                &format!("Rollback of deployment {}", original_id),
            )
            .await?;
            let job_id = state_clone
                .salesforce
                .deploy(
                    &state_clone.db,
                    &target,
                    &rollback_path,
                    request.test_level,
                    &request.specified_tests,
                    false,
                )
                .await?;
            state_clone.db.set_deployment_artifacts(
                &id_clone,
                &log_path.to_string_lossy(),
                None,
                Some(&job_id),
            )?;
            let result = state_clone
                .salesforce
                .wait_for_deploy(&state_clone.db, &target, &job_id)
                .await?;
            append_json_log(&log_path, "Rollback result", &result).await?;
            state_clone.db.update_deployment_status(
                &id_clone,
                DeploymentStatus::RolledBack,
                None,
            )?;
            state_clone.db.update_deployment_status(
                &original_id,
                DeploymentStatus::RolledBack,
                None,
            )?;
            Ok(())
        }
        .await;
        if let Err(error) = result {
            let _ = state_clone.db.update_deployment_status(
                &id_clone,
                DeploymentStatus::Failed,
                Some(&error.to_string()),
            );
        }
        let _ = app_clone.emit("deployments:changed", ());
    });
    Ok(id)
}

pub fn validate_request(state: &AppState, request: &DeploymentRequest) -> Result<()> {
    if request.source_org_id == request.target_org_id {
        return Err(AppError::Validation(
            "Source and target orgs must be different".into(),
        ));
    }
    if request.components.is_empty() {
        return Err(AppError::Validation(
            "Select at least one metadata component".into(),
        ));
    }
    if request.components.iter().any(|component| {
        component.name.trim().is_empty() || component.metadata_type.trim().is_empty()
    }) {
        return Err(AppError::Validation(
            "Metadata type and component name are required".into(),
        ));
    }
    if request.test_level == crate::models::TestLevel::RunSpecifiedTests
        && request.specified_tests.is_empty()
    {
        return Err(AppError::Validation(
            "Enter at least one Apex test class".into(),
        ));
    }
    let target = state.db.get_org(&request.target_org_id)?;
    if target.org_type == crate::models::OrgType::Production
        && request.test_level == crate::models::TestLevel::NoTestRun
    {
        return Err(AppError::Validation(
            "Production deployments require an Apex test level".into(),
        ));
    }
    Ok(())
}

fn progress(app: &AppHandle, id: &str, status: DeploymentStatus, message: &str) {
    let _ = app.emit(
        "deployment:progress",
        DeploymentProgress {
            id: id.into(),
            status,
            message: message.into(),
        },
    );
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

async fn append_log(path: &Path, text: &str) -> Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await?;
    file.write_all(format!("[{}] {text}\n", chrono::Utc::now().to_rfc3339()).as_bytes())
        .await?;
    Ok(())
}

async fn append_json_log(path: &Path, title: &str, value: &serde_json::Value) -> Result<()> {
    append_log(
        path,
        &format!("{title}\n{}", serde_json::to_string_pretty(value)?),
    )
    .await
}
