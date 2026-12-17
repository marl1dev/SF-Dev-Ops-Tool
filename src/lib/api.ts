import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Comparison, DashboardStats, Deployment, DeploymentProgress, DeploymentRequest, MetadataComponent, MetadataGroups, Org, Pipeline, PipelineInput, Schedule, ScheduleInput } from '../types';

export const isTauri = '__TAURI_INTERNALS__' in window;
const wait = (ms = 350) => new Promise((resolve) => setTimeout(resolve, ms));
const now = () => new Date().toISOString();
const future = (hours: number) => new Date(Date.now() + hours * 3_600_000).toISOString();

const demoOrgs: Org[] = [
  { id: 'dev', name: 'Development', alias: 'relay-dev', instance_url: 'https://dev.example.my.salesforce.com', username: 'release@example.com.dev', org_type: 'developer', oauth_client_id: 'preview', token_expires_at: future(2), created_at: now(), last_used_at: now() },
  { id: 'qa', name: 'QA Sandbox', alias: 'relay-qa', instance_url: 'https://qa.example.my.salesforce.com', username: 'release@example.com.qa', org_type: 'sandbox', oauth_client_id: 'preview', token_expires_at: future(2), created_at: now(), last_used_at: now() },
  { id: 'uat', name: 'UAT Sandbox', alias: 'relay-uat', instance_url: 'https://uat.example.my.salesforce.com', username: 'release@example.com.uat', org_type: 'sandbox', oauth_client_id: 'preview', token_expires_at: future(2), created_at: now(), last_used_at: now() },
  { id: 'prod', name: 'Production', alias: 'relay-prod', instance_url: 'https://example.my.salesforce.com', username: 'release@example.com', org_type: 'production', oauth_client_id: 'preview', token_expires_at: future(2), created_at: now(), last_used_at: now() },
];

const demoRequest: DeploymentRequest = {
  source_org_id: 'dev', target_org_id: 'qa', pipeline_id: 'pipeline', description: 'Billing automation improvements',
  components: [{ type: 'ApexClass', name: 'BillingService' }, { type: 'ApexClass', name: 'InvoiceCalculator' }, { type: 'Flow', name: 'Invoice_Approval' }],
  test_level: 'run_local_tests', specified_tests: [], check_only: false,
};

let demoDeployments: Deployment[] = [
  { ...demoRequest, id: 'dep-1048', source_org_name: 'Development', target_org_name: 'QA Sandbox', status: 'deploying', salesforce_job_id: '0Af8A000001abCd', schedule_id: null, log_path: 'preview.log', rollback_path: null, error: null, created_at: future(-0.15), started_at: future(-0.14), finished_at: null },
  { ...demoRequest, id: 'dep-1047', description: 'Case routing updates', source_org_name: 'Development', target_org_name: 'QA Sandbox', status: 'succeeded', salesforce_job_id: '0Af8A000001a9xZ', schedule_id: null, log_path: 'preview.log', rollback_path: 'preview', error: null, created_at: future(-5), started_at: future(-5), finished_at: future(-4.95) },
  { ...demoRequest, id: 'dep-1046', description: 'UAT release candidate', source_org_id: 'qa', target_org_id: 'uat', source_org_name: 'QA Sandbox', target_org_name: 'UAT Sandbox', status: 'awaiting_approval', salesforce_job_id: null, schedule_id: null, log_path: null, rollback_path: null, error: null, created_at: future(-21), started_at: null, finished_at: null },
  { ...demoRequest, id: 'dep-1045', description: 'Opportunity validation rules', source_org_name: 'Development', target_org_name: 'QA Sandbox', status: 'failed', salesforce_job_id: '0Af8A000001a7tP', schedule_id: null, log_path: 'preview.log', rollback_path: null, error: 'BillingServiceTest: System.AssertException: Assertion Failed', created_at: future(-29), started_at: future(-29), finished_at: future(-28.9) },
];

let demoSchedules: Schedule[] = [
  { id: 'sch-1', name: 'QA regression validation', deployment: { ...demoRequest, check_only: true }, run_at: future(5), timezone: Intl.DateTimeFormat().resolvedOptions().timeZone, catch_up_window_seconds: 86400, status: 'active', last_error: null, created_at: now(), updated_at: now() },
  { id: 'sch-2', name: 'Production release · March', deployment: { ...demoRequest, source_org_id: 'uat', target_org_id: 'prod', test_level: 'run_local_tests' }, run_at: future(51), timezone: 'America/New_York', catch_up_window_seconds: 3600, status: 'active', last_error: null, created_at: now(), updated_at: now() },
];

const demoPipeline: Pipeline = {
  id: 'pipeline', name: 'Default promotion path', description: 'Dev → QA → UAT → Production',
  stages: [
    { id: 'st-dev', pipeline_id: 'pipeline', name: 'Development', position: 0, target_org_id: 'dev', requires_approval: false, requires_check_only: false },
    { id: 'st-qa', pipeline_id: 'pipeline', name: 'QA', position: 1, target_org_id: 'qa', requires_approval: false, requires_check_only: false },
    { id: 'st-uat', pipeline_id: 'pipeline', name: 'UAT', position: 2, target_org_id: 'uat', requires_approval: true, requires_check_only: false },
    { id: 'st-prod', pipeline_id: 'pipeline', name: 'Production', position: 3, target_org_id: 'prod', requires_approval: true, requires_check_only: true },
  ],
};

const demoStats: DashboardStats = { active_orgs: 4, deployments_this_month: 18, success_rate: 94.4, upcoming_schedules: 2 };
export const demoComponents: MetadataComponent[] = [
  { type: 'ApexClass', name: 'BillingService' }, { type: 'ApexClass', name: 'InvoiceCalculator' },
  { type: 'ApexClass', name: 'AccountSyncHandler' }, { type: 'ApexTrigger', name: 'InvoiceTrigger' },
  { type: 'Flow', name: 'Invoice_Approval' }, { type: 'Flow', name: 'Case_Escalation' },
  { type: 'LightningComponentBundle', name: 'billingConsole' }, { type: 'PermissionSet', name: 'Billing_Manager' },
];

async function call<T>(command: string, args: Record<string, unknown> | undefined, fallback: () => T | Promise<T>): Promise<T> {
  if (isTauri) return invoke<T>(command, args);
  await wait();
  return fallback();
}

export const api = {
  listOrgs: () => call<Org[]>('list_orgs', undefined, () => demoOrgs),
  listPipelines: () => call<Pipeline[]>('list_pipelines', undefined, () => [demoPipeline]),
  savePipeline: (pipelineId: string | null, input: PipelineInput) => call<void>('save_pipeline', { pipelineId, input }, () => undefined),
  listDeployments: () => call<Deployment[]>('list_deployments', undefined, () => demoDeployments),
  listSchedules: () => call<Schedule[]>('list_schedules', undefined, () => demoSchedules),
  stats: () => call<DashboardStats>('dashboard_stats', undefined, () => demoStats),
  metadataGroups: () => call<MetadataGroups>('metadata_groups', undefined, () => ({ Apex: ['ApexClass', 'ApexTrigger'], Automation: ['Flow'], 'User interface': ['LightningComponentBundle'], Security: ['PermissionSet'] })),
  triggerDeployment: (request: DeploymentRequest) => call<Deployment>('trigger_deployment', { request }, () => {
    const deployment: Deployment = { ...request, id: `dep-${Date.now()}`, source_org_name: demoOrgs.find((org) => org.id === request.source_org_id)?.name ?? 'Source', target_org_name: demoOrgs.find((org) => org.id === request.target_org_id)?.name ?? 'Target', status: 'deploying', salesforce_job_id: null, schedule_id: null, log_path: 'preview.log', rollback_path: null, error: null, created_at: now(), started_at: now(), finished_at: null };
    demoDeployments = [deployment, ...demoDeployments];
    setTimeout(() => { deployment.status = 'succeeded'; deployment.finished_at = now(); }, 2500);
    return deployment;
  }),
  createSchedule: (input: ScheduleInput) => call<Schedule>('create_schedule', { input }, () => {
    const schedule: Schedule = { ...input, id: `sch-${Date.now()}`, status: 'active', last_error: null, created_at: now(), updated_at: now() };
    demoSchedules = [...demoSchedules, schedule];
    return schedule;
  }),
  updateSchedule: (scheduleId: string, input: ScheduleInput) => call<Schedule>('update_schedule', { scheduleId, input }, () => {
    const existing = demoSchedules.find((schedule) => schedule.id === scheduleId)!;
    const updated = { ...existing, ...input, status: 'active' as const, updated_at: now() };
    demoSchedules = demoSchedules.map((schedule) => schedule.id === scheduleId ? updated : schedule);
    return updated;
  }),
  cancelSchedule: (scheduleId: string) => call<void>('cancel_schedule', { scheduleId }, () => { demoSchedules = demoSchedules.map((schedule) => schedule.id === scheduleId ? { ...schedule, status: 'cancelled' } : schedule); }),
  pauseSchedule: (scheduleId: string) => call<void>('pause_schedule', { scheduleId }, () => { demoSchedules = demoSchedules.map((schedule) => schedule.id === scheduleId ? { ...schedule, status: 'paused' } : schedule); }),
  resumeSchedule: (scheduleId: string) => call<void>('resume_schedule', { scheduleId }, () => { demoSchedules = demoSchedules.map((schedule) => schedule.id === scheduleId ? { ...schedule, status: 'active' } : schedule); }),
  listMetadata: (orgId: string, metadataType: string) => call<string[]>('list_metadata', { orgId, metadataType }, () => demoComponents.filter((item) => item.type === metadataType).map((item) => item.name)),
  compareOrgs: (sourceOrgId: string, targetOrgId: string, components: MetadataComponent[]) => call<Comparison[]>('compare_orgs', { sourceOrgId, targetOrgId, components }, () => components.map((component, index) => ({ metadata_type: component.type, name: component.name, status: index === 0 ? 'changed' : index === 1 ? 'added' : 'unchanged', source_hash: null, target_hash: null }))),
  deploymentLog: (deploymentId: string) => call<string>('deployment_log', { deploymentId }, () => `[${now()}] Deployment ${deploymentId}\n[${now()}] Retrieved 3 metadata components\n[${now()}] Target snapshot completed\n[${now()}] Salesforce job 0Af8A000001abCd\n[${now()}] Validation completed successfully\nStatus: Succeeded`),
  rollback: (deploymentId: string) => call<string>('rollback_deployment', { deploymentId }, () => `rollback-${Date.now()}`),
  approve: (deploymentId: string, approver: string, note: string) => call<void>('approve_deployment', { deploymentId, approver, note }, () => { demoDeployments = demoDeployments.map((deployment) => deployment.id === deploymentId ? { ...deployment, status: 'deploying' } : deployment); }),
  connectOrg: (input: { name: string; login_url: string; client_id: string; org_type: string }) => call<Org>('connect_org', { input }, () => ({ ...demoOrgs[0], id: `org-${Date.now()}`, name: input.name, org_type: input.org_type as Org['org_type'], username: 'you@example.com' })),
  disconnectOrg: (orgId: string) => call<void>('disconnect_org', { orgId }, () => undefined),
};

export function onProgress(callback: (progress: DeploymentProgress) => void) {
  if (!isTauri) return () => undefined;
  const unlisten = listen<DeploymentProgress>('deployment:progress', (event) => callback(event.payload));
  return () => { void unlisten.then((dispose) => dispose()); };
}

export function onDataChanged(callback: () => void) {
  if (!isTauri) return () => undefined;
  const deployments = listen('deployments:changed', callback);
  const schedules = listen('schedules:changed', callback);
  return () => { void deployments.then((dispose) => dispose()); void schedules.then((dispose) => dispose()); };
}
