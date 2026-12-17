import { useState } from 'react';
import { ArrowLeft, ArrowRight, Check, CheckCircle2, GitCompareArrows, Rocket, ShieldCheck } from 'lucide-react';
import { api } from '../lib/api';
import type { DeploymentRequest, MetadataComponent, Org, Pipeline, Schedule, TestLevel } from '../types';
import MetadataPicker from './MetadataPicker';
import ScheduleForm from './ScheduleForm';
import { InlineError, Modal, SubmitButton } from './ui';

interface Props {
  orgs: Org[];
  pipelines: Pipeline[];
  groups: Record<string, string[]>;
  initialComponents?: MetadataComponent[];
  initialSchedule?: Schedule;
  scheduleOnly?: boolean;
  onClose: () => void;
  onComplete: (message: string) => void;
}

const steps = ['Orgs', 'Components', 'Options', 'Review'];

export default function DeploymentWizard({ orgs, pipelines, groups, initialComponents = [], initialSchedule, scheduleOnly = false, onClose, onComplete }: Props) {
  const initial = initialSchedule?.deployment;
  const [step, setStep] = useState(0);
  const [source, setSource] = useState(initial?.source_org_id ?? orgs[0]?.id ?? '');
  const [target, setTarget] = useState(initial?.target_org_id ?? orgs[1]?.id ?? '');
  const [pipeline, setPipeline] = useState(initial?.pipeline_id ?? pipelines[0]?.id ?? '');
  const [description, setDescription] = useState(initial?.description ?? '');
  const [components, setComponents] = useState<MetadataComponent[]>(initial?.components ?? initialComponents);
  const [testLevel, setTestLevel] = useState<TestLevel>(initial?.test_level ?? 'run_local_tests');
  const [tests, setTests] = useState(initial?.specified_tests.join('\n') ?? '');
  const [checkOnly, setCheckOnly] = useState(initial?.check_only ?? false);
  const [timing, setTiming] = useState<'now' | 'scheduled'>(scheduleOnly || initialSchedule ? 'scheduled' : 'now');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const sourceOrg = orgs.find((org) => org.id === source);
  const targetOrg = orgs.find((org) => org.id === target);
  const request: DeploymentRequest = {
    source_org_id: source, target_org_id: target, pipeline_id: pipeline || null,
    description: description.trim() || `${sourceOrg?.name ?? 'Source'} to ${targetOrg?.name ?? 'Target'} release`,
    components, test_level: testLevel, specified_tests: tests.split(/[\n,]/).map((test) => test.trim()).filter(Boolean), check_only: checkOnly,
  };

  const validateStep = () => {
    if (step === 0 && (!source || !target || source === target)) return 'Choose two different Salesforce orgs.';
    if (step === 1 && components.length === 0) return 'Select or add at least one metadata component.';
    if (step === 2 && testLevel === 'run_specified_tests' && request.specified_tests.length === 0) return 'Enter at least one Apex test class.';
    if (step === 2 && targetOrg?.org_type === 'production' && testLevel === 'no_test_run') return 'Production deployments require an Apex test level.';
    return '';
  };
  const next = () => {
    const message = validateStep();
    if (message) { setError(message); return; }
    setError(''); setStep((current) => Math.min(current + 1, 3));
  };
  const run = async () => {
    setBusy(true); setError('');
    try { await api.triggerDeployment(request); onComplete(checkOnly ? 'Validation started' : 'Deployment started'); }
    catch (reason) { setError(String(reason)); setBusy(false); }
  };

  return <Modal title={initialSchedule ? 'Edit scheduled deployment' : scheduleOnly ? 'Schedule a deployment' : 'Create deployment'} description="A guided, auditable path from source to target." onClose={onClose} wide>
    <ol className="wizard-steps" aria-label="Deployment setup progress">{steps.map((label, index) => <li key={label} className={index === step ? 'current' : index < step ? 'done' : ''} aria-current={index === step ? 'step' : undefined}><span>{index < step ? <Check size={14} /> : index + 1}</span>{label}</li>)}</ol>
    <div className="wizard-body">
      {error && <InlineError>{error}</InlineError>}
      {step === 0 && <div className="wizard-panel"><div className="panel-heading"><h3>Where are you deploying?</h3><p>Select authenticated orgs and the promotion path for this release.</p></div><div className="org-route-fields"><label className="field"><span>Source org</span><select value={source} onChange={(event) => setSource(event.target.value)}>{orgs.map((org) => <option value={org.id} key={org.id}>{org.name} · {org.username}</option>)}</select></label><span className="route-arrow"><ArrowRight size={20} /></span><label className="field"><span>Target org</span><select value={target} onChange={(event) => setTarget(event.target.value)}>{orgs.map((org) => <option value={org.id} key={org.id}>{org.name} · {org.username}</option>)}</select></label></div><label className="field full"><span>Deployment pipeline</span><select value={pipeline} onChange={(event) => setPipeline(event.target.value)}><option value="">No pipeline</option>{pipelines.map((item) => <option value={item.id} key={item.id}>{item.name}</option>)}</select></label><label className="field full"><span>Release description</span><input value={description} onChange={(event) => setDescription(event.target.value)} placeholder="e.g. Billing automation · release 2026.12" /></label></div>}
      {step === 1 && <div className="wizard-panel"><div className="panel-heading"><h3>Select metadata</h3><p>Browse the source org or add exact API names. Only selected components are packaged.</p></div><MetadataPicker groups={groups} sourceOrgId={source} selected={components} onChange={setComponents} /></div>}
      {step === 2 && <div className="wizard-panel"><div className="panel-heading"><h3>Validation and tests</h3><p>Choose how Salesforce verifies this deployment.</p></div><div className="choice-card"><label className="switch-row"><span><strong>Validation only</strong><small>Run a check-only deployment without saving changes to the target.</small></span><input type="checkbox" role="switch" checked={checkOnly} onChange={(event) => setCheckOnly(event.target.checked)} /></label></div><label className="field full"><span>Apex test level</span><select value={testLevel} onChange={(event) => setTestLevel(event.target.value as TestLevel)}><option value="no_test_run">No tests run (sandbox only)</option><option value="run_specified_tests">Run specified tests</option><option value="run_local_tests">Run all local tests</option><option value="run_all_tests_in_org">Run all tests in org</option></select><small>Production deployments must run tests. Local tests are recommended for most releases.</small></label>{testLevel === 'run_specified_tests' && <label className="field full"><span>Apex test classes</span><textarea value={tests} onChange={(event) => setTests(event.target.value)} rows={4} placeholder={'BillingServiceTest\nInvoiceCalculatorTest'} /><small>One class per line, or comma-separated.</small></label>}<div className="info-callout"><ShieldCheck size={19} /><div><strong>Safe by design</strong><p>Relay captures the target version before a real deployment. Rollback restores the captured source where metadata semantics allow.</p></div></div></div>}
      {step === 3 && <div className="wizard-panel"><div className="review-card"><div className="review-route"><div><small>SOURCE</small><strong>{sourceOrg?.name}</strong></div><GitCompareArrows size={21} /><div><small>TARGET</small><strong>{targetOrg?.name}</strong></div></div><dl className="review-details"><div><dt>Release</dt><dd>{request.description}</dd></div><div><dt>Components</dt><dd>{components.length} selected</dd></div><div><dt>Mode</dt><dd>{checkOnly ? 'Validation only' : 'Deploy changes'}</dd></div><div><dt>Apex tests</dt><dd>{testLevel.replaceAll('_', ' ')}</dd></div></dl><div className="component-chips">{components.map((item) => <span key={`${item.type}-${item.name}`}>{item.name}</span>)}</div></div>
        {!scheduleOnly && !initialSchedule && <div className="timing-options" role="group" aria-label="Deployment timing"><button className={timing === 'now' ? 'selected' : ''} onClick={() => setTiming('now')}><Rocket size={18} /><span><strong>Deploy now</strong><small>Start immediately</small></span></button><button className={timing === 'scheduled' ? 'selected' : ''} onClick={() => setTiming('scheduled')}><CheckCircle2 size={18} /><span><strong>Schedule</strong><small>Choose a release window</small></span></button></div>}
        {timing === 'scheduled' ? <ScheduleForm deployment={request} initial={initialSchedule} onScheduled={onComplete} onCancel={() => setStep(2)} /> : <div className="modal-actions review-actions"><button className="button secondary" onClick={() => setStep(2)}><ArrowLeft size={16} />Back</button><SubmitButton busy={busy} busyLabel="Starting deployment…" className="button primary" onClick={() => void run()}><Rocket size={17} />{checkOnly ? 'Start validation' : 'Start deployment'}</SubmitButton></div>}
      </div>}
    </div>
    {step < 3 && <div className="modal-actions wizard-footer"><button className="button secondary" onClick={step === 0 ? onClose : () => { setError(''); setStep(step - 1); }}>{step === 0 ? 'Cancel' : <><ArrowLeft size={16} />Back</>}</button><button className="button primary" onClick={next}>Continue<ArrowRight size={16} /></button></div>}
  </Modal>;
}
