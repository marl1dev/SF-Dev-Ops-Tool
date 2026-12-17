use crate::{deployment, models::ScheduleStatus, state::AppState};
use chrono::Utc;
use std::{sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

pub const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub fn start(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) = process_due(&app, &state).await {
                let _ = app.emit("scheduler:error", error.to_string());
            }
        }
    });
}

async fn process_due(app: &AppHandle, state: &Arc<AppState>) -> crate::error::Result<()> {
    for claimed in state.db.claim_due_schedules(Utc::now())? {
        let schedule = claimed.schedule;
        if claimed.missed {
            let _ = app
                .notification()
                .builder()
                .title("Scheduled deployment missed")
                .body(format!(
                    "{} was outside its catch-up window. Review and reschedule it.",
                    schedule.name
                ))
                .show();
            let _ = app.emit("schedules:changed", ());
            continue;
        }
        let result = deployment::submit(
            app.clone(),
            state.clone(),
            schedule.deployment.clone(),
            Some(schedule.id.clone()),
        );
        match result {
            Ok(deployment_id) => {
                state
                    .db
                    .set_schedule_status(&schedule.id, ScheduleStatus::Completed, None)?;
                let _ = app.emit(
                    "deployment:progress",
                    deployment::DeploymentProgress {
                        id: deployment_id,
                        status: crate::models::DeploymentStatus::Queued,
                        message: format!("Started from schedule: {}", schedule.name),
                    },
                );
            }
            Err(error) => {
                state.db.set_schedule_status(
                    &schedule.id,
                    ScheduleStatus::Failed,
                    Some(&error.to_string()),
                )?;
                let _ = app
                    .notification()
                    .builder()
                    .title("Scheduled deployment failed to start")
                    .body(format!("{}: {}", schedule.name, error))
                    .show();
            }
        }
        let _ = app.emit("schedules:changed", ());
    }
    Ok(())
}
