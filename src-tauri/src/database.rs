use crate::{
    error::{AppError, Result},
    models::{
        DashboardStats, Deployment, DeploymentRequest, DeploymentStatus, Org, OrgType, Pipeline,
        PipelineInput, PipelineStage, Schedule, ScheduleInput, ScheduleStatus, TestLevel,
    },
};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::{path::Path, str::FromStr, sync::Mutex};
use uuid::Uuid;

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

CREATE TABLE IF NOT EXISTS orgs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    alias TEXT NOT NULL UNIQUE,
    instance_url TEXT NOT NULL,
    username TEXT NOT NULL,
    org_type TEXT NOT NULL,
    oauth_client_id TEXT NOT NULL,
    token_expires_at TEXT,
    created_at TEXT NOT NULL,
    last_used_at TEXT,
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS pipelines (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pipeline_stages (
    id TEXT PRIMARY KEY,
    pipeline_id TEXT NOT NULL REFERENCES pipelines(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    position INTEGER NOT NULL,
    target_org_id TEXT REFERENCES orgs(id) ON DELETE SET NULL,
    requires_approval INTEGER NOT NULL DEFAULT 0,
    requires_check_only INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS schedules (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    deployment_json TEXT NOT NULL,
    run_at TEXT NOT NULL,
    timezone TEXT NOT NULL,
    status TEXT NOT NULL,
    catch_up_window_seconds INTEGER NOT NULL DEFAULT 86400,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS schedules_due_idx ON schedules(status, run_at);

CREATE TABLE IF NOT EXISTS deployments (
    id TEXT PRIMARY KEY,
    source_org_id TEXT NOT NULL REFERENCES orgs(id) ON DELETE RESTRICT,
    target_org_id TEXT NOT NULL REFERENCES orgs(id) ON DELETE RESTRICT,
    pipeline_id TEXT REFERENCES pipelines(id) ON DELETE SET NULL,
    description TEXT NOT NULL,
    components_json TEXT NOT NULL,
    test_level TEXT NOT NULL,
    specified_tests_json TEXT NOT NULL,
    check_only INTEGER NOT NULL,
    status TEXT NOT NULL,
    salesforce_job_id TEXT,
    schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    log_path TEXT,
    rollback_path TEXT,
    error TEXT,
    created_at TEXT NOT NULL,
    started_at TEXT,
    finished_at TEXT
);
CREATE INDEX IF NOT EXISTS deployments_created_idx ON deployments(created_at DESC);

CREATE TABLE IF NOT EXISTS approvals (
    id TEXT PRIMARY KEY,
    deployment_id TEXT NOT NULL REFERENCES deployments(id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    approver TEXT,
    note TEXT,
    created_at TEXT NOT NULL,
    decided_at TEXT
);
"#;

pub struct Database {
    connection: Mutex<Connection>,
}

#[derive(Debug)]
pub struct ClaimedSchedule {
    pub schedule: Schedule,
    pub missed: bool,
}

impl Database {
    pub fn new(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(SCHEMA)?;
        let db = Self {
            connection: Mutex::new(connection),
        };
        db.ensure_default_pipeline()?;
        db.recover_interrupted_work()?;
        Ok(db)
    }

    pub fn in_memory() -> Result<Self> {
        let connection = Connection::open_in_memory()?;
        connection.execute_batch(SCHEMA)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| AppError::Internal("Database lock poisoned".into()))
    }

    fn ensure_default_pipeline(&self) -> Result<()> {
        let connection = self.lock()?;
        let count: i64 =
            connection.query_row("SELECT COUNT(*) FROM pipelines", [], |row| row.get(0))?;
        if count > 0 {
            return Ok(());
        }
        let pipeline_id = Uuid::new_v4().to_string();
        connection.execute(
            "INSERT INTO pipelines (id, name, description, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                pipeline_id,
                "Default promotion path",
                "Dev → QA → UAT → Production",
                timestamp(Utc::now())
            ],
        )?;
        for (position, (name, approval)) in [
            ("Development", false),
            ("QA", false),
            ("UAT", true),
            ("Production", true),
        ]
        .iter()
        .enumerate()
        {
            connection.execute(
                "INSERT INTO pipeline_stages (id, pipeline_id, name, position, requires_approval, requires_check_only) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![Uuid::new_v4().to_string(), pipeline_id, name, position as i64, approval, position == 3],
            )?;
        }
        Ok(())
    }

    fn recover_interrupted_work(&self) -> Result<()> {
        let connection = self.lock()?;
        connection.execute(
            "UPDATE schedules SET status = 'active', updated_at = ?1 WHERE status = 'running'",
            params![timestamp(Utc::now())],
        )?;
        connection.execute(
            "UPDATE deployments SET status = 'failed', error = 'Application stopped before completion', finished_at = ?1 WHERE status IN ('queued', 'retrieving', 'snapshotting', 'deploying')",
            params![timestamp(Utc::now())],
        )?;
        Ok(())
    }

    pub fn upsert_org(&self, org: &Org) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO orgs (id, name, alias, instance_url, username, org_type, oauth_client_id, token_expires_at, created_at, last_used_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, alias=excluded.alias, instance_url=excluded.instance_url,
             username=excluded.username, org_type=excluded.org_type, oauth_client_id=excluded.oauth_client_id,
             token_expires_at=excluded.token_expires_at, last_used_at=excluded.last_used_at",
            params![org.id, org.name, org.alias, org.instance_url, org.username, org.org_type.as_str(),
                org.oauth_client_id, org.token_expires_at.map(timestamp), timestamp(org.created_at), org.last_used_at.map(timestamp)],
        )?;
        Ok(())
    }

    pub fn list_orgs(&self) -> Result<Vec<Org>> {
        let connection = self.lock()?;
        let mut statement =
            connection.prepare("SELECT * FROM orgs WHERE is_active=1 ORDER BY name")?;
        let rows = statement.query_map([], org_from_row)?;
        collect_rows(rows)
    }

    pub fn get_org(&self, id: &str) -> Result<Org> {
        self.lock()?
            .query_row("SELECT * FROM orgs WHERE id = ?1", [id], org_from_row)
            .map_err(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => {
                    AppError::Validation("Salesforce org not found".into())
                }
                other => other.into(),
            })
    }

    pub fn delete_org(&self, id: &str) -> Result<()> {
        let changed = self.lock()?.execute(
            "UPDATE orgs SET is_active=0 WHERE id = ?1 AND is_active=1",
            [id],
        )?;
        if changed == 0 {
            return Err(AppError::Validation("Salesforce org not found".into()));
        }
        Ok(())
    }

    pub fn list_pipelines(&self) -> Result<Vec<Pipeline>> {
        let connection = self.lock()?;
        let mut statement =
            connection.prepare("SELECT id, name, description FROM pipelines ORDER BY name")?;
        let pipelines = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut result = Vec::new();
        for (id, name, description) in pipelines {
            let mut stages_statement = connection.prepare(
                "SELECT * FROM pipeline_stages WHERE pipeline_id = ?1 ORDER BY position",
            )?;
            let stages = stages_statement.query_map([&id], |row| {
                Ok(PipelineStage {
                    id: row.get("id")?,
                    pipeline_id: row.get("pipeline_id")?,
                    name: row.get("name")?,
                    position: row.get("position")?,
                    target_org_id: row.get("target_org_id")?,
                    requires_approval: row.get("requires_approval")?,
                    requires_check_only: row.get("requires_check_only")?,
                })
            })?;
            result.push(Pipeline {
                id,
                name,
                description,
                stages: collect_rows(stages)?,
            });
        }
        Ok(result)
    }

    pub fn save_pipeline(&self, pipeline_id: Option<&str>, input: &PipelineInput) -> Result<()> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let id = pipeline_id
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        if pipeline_id.is_some() {
            let changed = transaction.execute(
                "UPDATE pipelines SET name=?2, description=?3 WHERE id=?1",
                params![id, input.name.trim(), input.description.trim()],
            )?;
            if changed == 0 {
                return Err(AppError::Validation("Pipeline not found".into()));
            }
            transaction.execute("DELETE FROM pipeline_stages WHERE pipeline_id=?1", [&id])?;
        } else {
            transaction.execute(
                "INSERT INTO pipelines (id, name, description, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    id,
                    input.name.trim(),
                    input.description.trim(),
                    timestamp(Utc::now())
                ],
            )?;
        }
        for (position, stage) in input.stages.iter().enumerate() {
            transaction.execute(
                "INSERT INTO pipeline_stages (id, pipeline_id, name, position, target_org_id, requires_approval, requires_check_only) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![Uuid::new_v4().to_string(), id, stage.name.trim(), position as i64, stage.target_org_id, stage.requires_approval, stage.requires_check_only],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn stage_requires_approval(&self, pipeline_id: &str, target_org_id: &str) -> Result<bool> {
        let required = self.lock()?.query_row(
            "SELECT requires_approval FROM pipeline_stages WHERE pipeline_id = ?1 AND target_org_id = ?2",
            params![pipeline_id, target_org_id], |row| row.get::<_, bool>(0),
        ).optional()?;
        Ok(required.unwrap_or(false))
    }

    pub fn create_schedule(&self, input: &ScheduleInput) -> Result<Schedule> {
        let now = Utc::now();
        let schedule = Schedule {
            id: Uuid::new_v4().to_string(),
            name: input.name.trim().to_string(),
            deployment: input.deployment.clone(),
            run_at: input.run_at,
            timezone: input.timezone.clone(),
            status: ScheduleStatus::Active,
            catch_up_window_seconds: input.catch_up_window_seconds.unwrap_or(86_400),
            last_error: None,
            created_at: now,
            updated_at: now,
        };
        self.lock()?.execute(
            "INSERT INTO schedules (id, name, deployment_json, run_at, timezone, status, catch_up_window_seconds, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?7, ?7)",
            params![schedule.id, schedule.name, serde_json::to_string(&schedule.deployment)?, timestamp(schedule.run_at),
                schedule.timezone, schedule.catch_up_window_seconds, timestamp(now)],
        )?;
        Ok(schedule)
    }

    pub fn update_schedule(&self, id: &str, input: &ScheduleInput) -> Result<Schedule> {
        let changed = self.lock()?.execute(
            "UPDATE schedules SET name=?2, deployment_json=?3, run_at=?4, timezone=?5,
             catch_up_window_seconds=?6, status='active', last_error=NULL, updated_at=?7
             WHERE id=?1 AND status IN ('active', 'paused', 'missed', 'failed')",
            params![
                id,
                input.name.trim(),
                serde_json::to_string(&input.deployment)?,
                timestamp(input.run_at),
                input.timezone,
                input.catch_up_window_seconds.unwrap_or(86_400),
                timestamp(Utc::now())
            ],
        )?;
        if changed == 0 {
            return Err(AppError::Validation(
                "Only upcoming, paused, missed, or failed schedules can be edited".into(),
            ));
        }
        self.get_schedule(id)
    }

    pub fn get_schedule(&self, id: &str) -> Result<Schedule> {
        self.lock()?
            .query_row(
                "SELECT * FROM schedules WHERE id = ?1",
                [id],
                schedule_from_row,
            )
            .map_err(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => {
                    AppError::Validation("Schedule not found".into())
                }
                other => other.into(),
            })
    }

    pub fn list_schedules(&self) -> Result<Vec<Schedule>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare("SELECT * FROM schedules ORDER BY run_at ASC")?;
        let rows = statement.query_map([], schedule_from_row)?;
        collect_rows(rows)
    }

    pub fn set_schedule_status(
        &self,
        id: &str,
        status: ScheduleStatus,
        error: Option<&str>,
    ) -> Result<()> {
        self.lock()?.execute(
            "UPDATE schedules SET status=?2, last_error=?3, updated_at=?4 WHERE id=?1",
            params![id, status.as_str(), error, timestamp(Utc::now())],
        )?;
        Ok(())
    }

    pub fn cancel_schedule(&self, id: &str) -> Result<()> {
        let changed = self.lock()?.execute(
            "UPDATE schedules SET status='cancelled', updated_at=?2 WHERE id=?1 AND status IN ('active', 'paused', 'missed', 'failed')",
            params![id, timestamp(Utc::now())],
        )?;
        if changed == 0 {
            return Err(AppError::Validation(
                "This schedule is already running or closed".into(),
            ));
        }
        Ok(())
    }

    pub fn claim_due_schedules(&self, now: DateTime<Utc>) -> Result<Vec<ClaimedSchedule>> {
        let mut connection = self.lock()?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut statement = transaction.prepare(
            "SELECT * FROM schedules WHERE status='active' AND run_at <= ?1 ORDER BY run_at",
        )?;
        let due = statement
            .query_map([timestamp(now)], schedule_from_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut claimed = Vec::new();
        for schedule in due {
            let age = now.signed_duration_since(schedule.run_at).num_seconds();
            let missed = age > schedule.catch_up_window_seconds;
            transaction.execute(
                "UPDATE schedules SET status=?2, last_error=?3, updated_at=?4 WHERE id=?1 AND status='active'",
                params![schedule.id, if missed { "missed" } else { "running" },
                    if missed { Some("The application was closed beyond this schedule's catch-up window") } else { None },
                    timestamp(now)],
            )?;
            claimed.push(ClaimedSchedule { schedule, missed });
        }
        transaction.commit()?;
        Ok(claimed)
    }

    pub fn insert_deployment(
        &self,
        request: &DeploymentRequest,
        schedule_id: Option<&str>,
        status: DeploymentStatus,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        self.lock()?.execute(
            "INSERT INTO deployments (id, source_org_id, target_org_id, pipeline_id, description, components_json,
             test_level, specified_tests_json, check_only, status, schedule_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![id, request.source_org_id, request.target_org_id, request.pipeline_id, request.description,
                serde_json::to_string(&request.components)?, request.test_level.as_cli_arg(), serde_json::to_string(&request.specified_tests)?,
                request.check_only, status.as_str(), schedule_id, timestamp(Utc::now())],
        )?;
        Ok(id)
    }

    pub fn get_deployment_request(&self, id: &str) -> Result<DeploymentRequest> {
        self.lock()?.query_row(
            "SELECT source_org_id, target_org_id, pipeline_id, description, components_json, test_level, specified_tests_json, check_only FROM deployments WHERE id=?1",
            [id], |row| {
                let components: String = row.get(4)?;
                let tests: String = row.get(6)?;
                let level: String = row.get(5)?;
                Ok(DeploymentRequest {
                    source_org_id: row.get(0)?, target_org_id: row.get(1)?, pipeline_id: row.get(2)?, description: row.get(3)?,
                    components: serde_json::from_str(&components).unwrap_or_default(), test_level: parse_test_level(&level),
                    specified_tests: serde_json::from_str(&tests).unwrap_or_default(), check_only: row.get(7)?,
                })
            }).map_err(Into::into)
    }

    pub fn update_deployment_status(
        &self,
        id: &str,
        status: DeploymentStatus,
        error: Option<&str>,
    ) -> Result<()> {
        let started = matches!(
            status,
            DeploymentStatus::Retrieving
                | DeploymentStatus::Snapshotting
                | DeploymentStatus::Deploying
        );
        let finished = matches!(
            status,
            DeploymentStatus::Succeeded
                | DeploymentStatus::Failed
                | DeploymentStatus::Cancelled
                | DeploymentStatus::RolledBack
        );
        self.lock()?.execute(
            "UPDATE deployments SET status=?2, error=?3,
             started_at=CASE WHEN ?4 THEN COALESCE(started_at, ?5) ELSE started_at END,
             finished_at=CASE WHEN ?6 THEN ?5 ELSE finished_at END WHERE id=?1",
            params![
                id,
                status.as_str(),
                error,
                started,
                timestamp(Utc::now()),
                finished
            ],
        )?;
        Ok(())
    }

    pub fn set_deployment_artifacts(
        &self,
        id: &str,
        log_path: &str,
        rollback_path: Option<&str>,
        job_id: Option<&str>,
    ) -> Result<()> {
        self.lock()?.execute(
            "UPDATE deployments SET log_path=?2, rollback_path=COALESCE(?3, rollback_path), salesforce_job_id=COALESCE(?4, salesforce_job_id) WHERE id=?1",
            params![id, log_path, rollback_path, job_id],
        )?;
        Ok(())
    }

    pub fn list_deployments(&self) -> Result<Vec<Deployment>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT d.*, s.name, t.name FROM deployments d JOIN orgs s ON s.id=d.source_org_id JOIN orgs t ON t.id=d.target_org_id ORDER BY d.created_at DESC LIMIT 250",
        )?;
        let rows = statement.query_map([], deployment_from_row)?;
        collect_rows(rows)
    }

    pub fn get_deployment(&self, id: &str) -> Result<Deployment> {
        self.lock()?.query_row(
            "SELECT d.*, s.name, t.name FROM deployments d JOIN orgs s ON s.id=d.source_org_id JOIN orgs t ON t.id=d.target_org_id WHERE d.id=?1",
            [id], deployment_from_row,
        ).map_err(Into::into)
    }

    pub fn create_approval(&self, deployment_id: &str) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO approvals (id, deployment_id, status, created_at) VALUES (?1, ?2, 'pending', ?3)",
            params![Uuid::new_v4().to_string(), deployment_id, timestamp(Utc::now())],
        )?;
        Ok(())
    }

    pub fn approve_deployment(
        &self,
        deployment_id: &str,
        approver: &str,
        note: &str,
    ) -> Result<()> {
        let changed = self.lock()?.execute(
            "UPDATE approvals SET status='approved', approver=?2, note=?3, decided_at=?4 WHERE deployment_id=?1 AND status='pending'",
            params![deployment_id, approver, note, timestamp(Utc::now())],
        )?;
        if changed == 0 {
            return Err(AppError::Validation(
                "No pending approval exists for this deployment".into(),
            ));
        }
        Ok(())
    }

    pub fn dashboard_stats(&self) -> Result<DashboardStats> {
        let connection = self.lock()?;
        let active_orgs =
            connection.query_row("SELECT COUNT(*) FROM orgs WHERE is_active=1", [], |row| {
                row.get(0)
            })?;
        let month = Utc::now().format("%Y-%m").to_string();
        let deployments_this_month = connection.query_row(
            "SELECT COUNT(*) FROM deployments WHERE created_at LIKE ?1",
            [format!("{month}%")],
            |row| row.get(0),
        )?;
        let (successful, closed): (i64, i64) = connection.query_row(
            "SELECT COALESCE(SUM(CASE WHEN status='succeeded' THEN 1 ELSE 0 END), 0), COUNT(*) FROM deployments WHERE status IN ('succeeded', 'failed') AND created_at LIKE ?1",
            [format!("{month}%")], |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let upcoming_schedules = connection.query_row(
            "SELECT COUNT(*) FROM schedules WHERE status='active'",
            [],
            |row| row.get(0),
        )?;
        Ok(DashboardStats {
            active_orgs,
            deployments_this_month,
            success_rate: if closed == 0 {
                100.0
            } else {
                successful as f64 * 100.0 / closed as f64
            },
            upcoming_schedules,
        })
    }
}

fn collect_rows<T>(
    rows: rusqlite::MappedRows<'_, impl FnMut(&Row<'_>) -> rusqlite::Result<T>>,
) -> Result<Vec<T>> {
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn timestamp(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Secs, true)
}
fn parse_timestamp(value: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&value)
        .map(|v| v.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn org_from_row(row: &Row<'_>) -> rusqlite::Result<Org> {
    let org_type: String = row.get("org_type")?;
    Ok(Org {
        id: row.get("id")?,
        name: row.get("name")?,
        alias: row.get("alias")?,
        instance_url: row.get("instance_url")?,
        username: row.get("username")?,
        org_type: OrgType::from_str(&org_type).unwrap_or(OrgType::Sandbox),
        oauth_client_id: row.get("oauth_client_id")?,
        token_expires_at: row
            .get::<_, Option<String>>("token_expires_at")?
            .map(parse_timestamp),
        created_at: parse_timestamp(row.get("created_at")?),
        last_used_at: row
            .get::<_, Option<String>>("last_used_at")?
            .map(parse_timestamp),
    })
}

fn schedule_from_row(row: &Row<'_>) -> rusqlite::Result<Schedule> {
    let deployment: String = row.get("deployment_json")?;
    let status: String = row.get("status")?;
    Ok(Schedule {
        id: row.get("id")?,
        name: row.get("name")?,
        deployment: serde_json::from_str(&deployment).unwrap_or_else(|_| empty_request()),
        run_at: parse_timestamp(row.get("run_at")?),
        timezone: row.get("timezone")?,
        status: ScheduleStatus::from_db(&status),
        catch_up_window_seconds: row.get("catch_up_window_seconds")?,
        last_error: row.get("last_error")?,
        created_at: parse_timestamp(row.get("created_at")?),
        updated_at: parse_timestamp(row.get("updated_at")?),
    })
}

fn empty_request() -> DeploymentRequest {
    DeploymentRequest {
        source_org_id: String::new(),
        target_org_id: String::new(),
        pipeline_id: None,
        description: String::new(),
        components: vec![],
        test_level: TestLevel::NoTestRun,
        specified_tests: vec![],
        check_only: true,
    }
}

fn parse_test_level(value: &str) -> TestLevel {
    match value {
        "RunSpecifiedTests" => TestLevel::RunSpecifiedTests,
        "RunLocalTests" => TestLevel::RunLocalTests,
        "RunAllTestsInOrg" => TestLevel::RunAllTestsInOrg,
        _ => TestLevel::NoTestRun,
    }
}

fn deployment_from_row(row: &Row<'_>) -> rusqlite::Result<Deployment> {
    let components: String = row.get("components_json")?;
    let tests: String = row.get("specified_tests_json")?;
    let level: String = row.get("test_level")?;
    let status: String = row.get("status")?;
    Ok(Deployment {
        id: row.get("id")?,
        source_org_id: row.get("source_org_id")?,
        source_org_name: row.get("name")?,
        target_org_id: row.get("target_org_id")?,
        target_org_name: row.get("name:1")?,
        pipeline_id: row.get("pipeline_id")?,
        description: row.get("description")?,
        components: serde_json::from_str(&components).unwrap_or_default(),
        test_level: parse_test_level(&level),
        specified_tests: serde_json::from_str(&tests).unwrap_or_default(),
        check_only: row.get("check_only")?,
        status: DeploymentStatus::from_db(&status),
        salesforce_job_id: row.get("salesforce_job_id")?,
        schedule_id: row.get("schedule_id")?,
        log_path: row.get("log_path")?,
        rollback_path: row.get("rollback_path")?,
        error: row.get("error")?,
        created_at: parse_timestamp(row.get("created_at")?),
        started_at: row
            .get::<_, Option<String>>("started_at")?
            .map(parse_timestamp),
        finished_at: row
            .get::<_, Option<String>>("finished_at")?
            .map(parse_timestamp),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MetadataComponent;

    fn request() -> DeploymentRequest {
        DeploymentRequest {
            source_org_id: "source".into(),
            target_org_id: "target".into(),
            pipeline_id: None,
            description: "Release 1".into(),
            components: vec![MetadataComponent {
                metadata_type: "ApexClass".into(),
                name: "BillingService".into(),
            }],
            test_level: TestLevel::RunLocalTests,
            specified_tests: vec![],
            check_only: true,
        }
    }

    fn org(id: &str) -> Org {
        Org {
            id: id.into(),
            name: id.into(),
            alias: id.into(),
            instance_url: "https://example.my.salesforce.com".into(),
            username: format!("{id}@example.com"),
            org_type: OrgType::Sandbox,
            oauth_client_id: "client".into(),
            token_expires_at: None,
            created_at: Utc::now(),
            last_used_at: None,
        }
    }

    #[test]
    fn due_schedule_is_claimed_only_once() {
        let db = Database::in_memory().unwrap();
        db.upsert_org(&org("source")).unwrap();
        db.upsert_org(&org("target")).unwrap();
        let schedule = db
            .create_schedule(&ScheduleInput {
                name: "QA release".into(),
                deployment: request(),
                run_at: Utc::now() - chrono::Duration::minutes(2),
                timezone: "UTC".into(),
                catch_up_window_seconds: Some(3600),
            })
            .unwrap();
        let first = db.claim_due_schedules(Utc::now()).unwrap();
        assert_eq!(first.len(), 1);
        assert!(!first[0].missed);
        assert_eq!(first[0].schedule.id, schedule.id);
        assert!(db.claim_due_schedules(Utc::now()).unwrap().is_empty());
    }

    #[test]
    fn old_schedule_is_marked_missed() {
        let db = Database::in_memory().unwrap();
        db.upsert_org(&org("source")).unwrap();
        db.upsert_org(&org("target")).unwrap();
        db.create_schedule(&ScheduleInput {
            name: "Old release".into(),
            deployment: request(),
            run_at: Utc::now() - chrono::Duration::hours(3),
            timezone: "UTC".into(),
            catch_up_window_seconds: Some(60),
        })
        .unwrap();
        let claimed = db.claim_due_schedules(Utc::now()).unwrap();
        assert!(claimed[0].missed);
        assert_eq!(
            db.list_schedules().unwrap()[0].status,
            ScheduleStatus::Missed
        );
    }
}
