export type OrgType = 'production' | 'sandbox' | 'scratch' | 'developer';
export type DeploymentStatus = 'queued' | 'awaiting_approval' | 'retrieving' | 'snapshotting' | 'deploying' | 'succeeded' | 'failed' | 'cancelled' | 'rolled_back';
export type ScheduleStatus = 'active' | 'paused' | 'running' | 'completed' | 'failed' | 'missed' | 'cancelled';
export type TestLevel = 'no_test_run' | 'run_specified_tests' | 'run_local_tests' | 'run_all_tests_in_org';

export interface Org {
  id: string;
  name: string;
  alias: string;
  instance_url: string;
  username: string;
  org_type: OrgType;
  oauth_client_id: string;
  token_expires_at: string | null;
  created_at: string;
  last_used_at: string | null;
}

export interface MetadataComponent { type: string; name: string }
export type MetadataGroups = Record<string, string[]>;

export interface DeploymentRequest {
  source_org_id: string;
  target_org_id: string;
  pipeline_id: string | null;
  description: string;
  components: MetadataComponent[];
  test_level: TestLevel;
  specified_tests: string[];
  check_only: boolean;
}

export interface Deployment extends Omit<DeploymentRequest, 'components'> {
  id: string;
  source_org_name: string;
  target_org_name: string;
  components: MetadataComponent[];
  status: DeploymentStatus;
  salesforce_job_id: string | null;
  schedule_id: string | null;
  log_path: string | null;
  rollback_path: string | null;
  error: string | null;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
}

export interface ScheduleInput {
  name: string;
  deployment: DeploymentRequest;
  run_at: string;
  timezone: string;
  catch_up_window_seconds: number;
}

export interface Schedule extends ScheduleInput {
  id: string;
  status: ScheduleStatus;
  last_error: string | null;
  created_at: string;
  updated_at: string;
}

export interface PipelineStage {
  id: string;
  pipeline_id: string;
  name: string;
  position: number;
  target_org_id: string | null;
  requires_approval: boolean;
  requires_check_only: boolean;
}

export interface PipelineInput {
  name: string;
  description: string;
  stages: Array<Pick<PipelineStage, 'name' | 'target_org_id' | 'requires_approval' | 'requires_check_only'>>;
}

export interface Pipeline {
  id: string;
  name: string;
  description: string;
  stages: PipelineStage[];
}

export interface Comparison {
  metadata_type: string;
  name: string;
  status: 'added' | 'removed' | 'changed' | 'unchanged';
  source_hash: string | null;
  target_hash: string | null;
}

export interface DashboardStats {
  active_orgs: number;
  deployments_this_month: number;
  success_rate: number;
  upcoming_schedules: number;
}

export interface WorkspaceData {
  orgs: Org[];
  pipelines: Pipeline[];
  deployments: Deployment[];
  schedules: Schedule[];
  stats: DashboardStats;
  metadataGroups: MetadataGroups;
}

export type Page = 'overview' | 'orgs' | 'changes' | 'pipelines' | 'deployments' | 'schedules' | 'history';

export interface DeploymentProgress {
  id: string;
  status: DeploymentStatus;
  message: string;
}
