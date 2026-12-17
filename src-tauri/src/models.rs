use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, str::FromStr};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OrgType {
    Production,
    Sandbox,
    Scratch,
    Developer,
}

impl OrgType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Sandbox => "sandbox",
            Self::Scratch => "scratch",
            Self::Developer => "developer",
        }
    }
}

impl FromStr for OrgType {
    type Err = crate::error::AppError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "production" => Ok(Self::Production),
            "sandbox" => Ok(Self::Sandbox),
            "scratch" => Ok(Self::Scratch),
            "developer" => Ok(Self::Developer),
            _ => Err(crate::error::AppError::Validation(format!(
                "Unknown org type: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Org {
    pub id: String,
    pub name: String,
    pub alias: String,
    pub instance_url: String,
    pub username: String,
    pub org_type: OrgType,
    pub oauth_client_id: String,
    pub token_expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataComponent {
    #[serde(rename = "type")]
    pub metadata_type: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TestLevel {
    NoTestRun,
    RunSpecifiedTests,
    RunLocalTests,
    RunAllTestsInOrg,
}

impl TestLevel {
    pub fn as_cli_arg(self) -> &'static str {
        match self {
            Self::NoTestRun => "NoTestRun",
            Self::RunSpecifiedTests => "RunSpecifiedTests",
            Self::RunLocalTests => "RunLocalTests",
            Self::RunAllTestsInOrg => "RunAllTestsInOrg",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentRequest {
    pub source_org_id: String,
    pub target_org_id: String,
    pub pipeline_id: Option<String>,
    pub description: String,
    pub components: Vec<MetadataComponent>,
    pub test_level: TestLevel,
    pub specified_tests: Vec<String>,
    pub check_only: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentStatus {
    Queued,
    AwaitingApproval,
    Retrieving,
    Snapshotting,
    Deploying,
    Succeeded,
    Failed,
    Cancelled,
    RolledBack,
}

impl DeploymentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Retrieving => "retrieving",
            Self::Snapshotting => "snapshotting",
            Self::Deploying => "deploying",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::RolledBack => "rolled_back",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "awaiting_approval" => Self::AwaitingApproval,
            "retrieving" => Self::Retrieving,
            "snapshotting" => Self::Snapshotting,
            "deploying" => Self::Deploying,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "rolled_back" => Self::RolledBack,
            _ => Self::Queued,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deployment {
    pub id: String,
    pub source_org_id: String,
    pub source_org_name: String,
    pub target_org_id: String,
    pub target_org_name: String,
    pub pipeline_id: Option<String>,
    pub description: String,
    pub components: Vec<MetadataComponent>,
    pub test_level: TestLevel,
    pub specified_tests: Vec<String>,
    pub check_only: bool,
    pub status: DeploymentStatus,
    pub salesforce_job_id: Option<String>,
    pub schedule_id: Option<String>,
    pub log_path: Option<String>,
    pub rollback_path: Option<String>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleStatus {
    Active,
    Paused,
    Running,
    Completed,
    Failed,
    Missed,
    Cancelled,
}

impl ScheduleStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Missed => "missed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "paused" => Self::Paused,
            "running" => Self::Running,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "missed" => Self::Missed,
            "cancelled" => Self::Cancelled,
            _ => Self::Active,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub deployment: DeploymentRequest,
    pub run_at: DateTime<Utc>,
    pub timezone: String,
    pub status: ScheduleStatus,
    pub catch_up_window_seconds: i64,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleInput {
    pub name: String,
    pub deployment: DeploymentRequest,
    pub run_at: DateTime<Utc>,
    pub timezone: String,
    pub catch_up_window_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStage {
    pub id: String,
    pub pipeline_id: String,
    pub name: String,
    pub position: i64,
    pub target_org_id: Option<String>,
    pub requires_approval: bool,
    pub requires_check_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStageInput {
    pub name: String,
    pub target_org_id: Option<String>,
    pub requires_approval: bool,
    pub requires_check_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineInput {
    pub name: String,
    pub description: String,
    pub stages: Vec<PipelineStageInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pipeline {
    pub id: String,
    pub name: String,
    pub description: String,
    pub stages: Vec<PipelineStage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comparison {
    pub metadata_type: String,
    pub name: String,
    pub status: String,
    pub source_hash: Option<String>,
    pub target_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardStats {
    pub active_orgs: i64,
    pub deployments_this_month: i64,
    pub success_rate: f64,
    pub upcoming_schedules: i64,
}

pub type MetadataGroups = HashMap<String, Vec<String>>;
