import { useState } from 'react';
import { ArrowDown, Plus, Trash2 } from 'lucide-react';
import { api } from '../lib/api';
import type { Org, Pipeline, PipelineInput } from '../types';
import { InlineError, Modal, SubmitButton } from './ui';

type EditableStage = PipelineInput['stages'][number];
const blankStages: EditableStage[] = [
  { name: 'Development', target_org_id: null, requires_approval: false, requires_check_only: false },
  { name: 'QA', target_org_id: null, requires_approval: false, requires_check_only: false },
  { name: 'UAT', target_org_id: null, requires_approval: true, requires_check_only: false },
  { name: 'Production', target_org_id: null, requires_approval: true, requires_check_only: true },
];

export default function PipelineEditor({ pipeline, orgs, onClose, onSaved }: { pipeline?: Pipeline; orgs: Org[]; onClose: () => void; onSaved: () => void }) {
  const [name, setName] = useState(pipeline?.name ?? 'Release promotion path');
  const [description, setDescription] = useState(pipeline?.description ?? '');
  const [stages, setStages] = useState<EditableStage[]>(pipeline?.stages.map(({ name, target_org_id, requires_approval, requires_check_only }) => ({ name, target_org_id, requires_approval, requires_check_only })) ?? blankStages);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const update = (index: number, value: Partial<EditableStage>) => setStages((current) => current.map((stage, position) => position === index ? { ...stage, ...value } : stage));
  const submit = async (event: React.FormEvent) => {
    event.preventDefault(); setError('');
    if (stages.length < 2 || stages.some((stage) => !stage.name.trim())) { setError('Add at least two stages and name every stage.'); return; }
    setBusy(true);
    try { await api.savePipeline(pipeline?.id ?? null, { name: name.trim(), description: description.trim(), stages }); onSaved(); }
    catch (reason) { setError(String(reason)); setBusy(false); }
  };
  return <Modal title={pipeline ? 'Edit pipeline' : 'Create pipeline'} description="Map orgs to ordered stages and define promotion gates." onClose={onClose} wide><form className="pipeline-editor" onSubmit={submit}>
    {error && <InlineError>{error}</InlineError>}<div className="form-grid two"><label className="field"><span>Pipeline name</span><input value={name} onChange={(event) => setName(event.target.value)} required /></label><label className="field"><span>Description</span><input value={description} onChange={(event) => setDescription(event.target.value)} placeholder="Dev → QA → Production" /></label></div>
    <div className="stage-editor-list">{stages.map((stage, index) => <div className="stage-editor-fragment" key={index}><div className="stage-editor-row"><span className="stage-position">{index + 1}</span><label className="field"><span>Stage name</span><input value={stage.name} onChange={(event) => update(index, { name: event.target.value })} required /></label><label className="field"><span>Target org</span><select value={stage.target_org_id ?? ''} onChange={(event) => update(index, { target_org_id: event.target.value || null })}><option value="">Assign later</option>{orgs.map((org) => <option key={org.id} value={org.id}>{org.name}</option>)}</select></label><label className="gate-checkbox"><input type="checkbox" checked={stage.requires_approval} onChange={(event) => update(index, { requires_approval: event.target.checked })} />Approval</label><label className="gate-checkbox"><input type="checkbox" checked={stage.requires_check_only} onChange={(event) => update(index, { requires_check_only: event.target.checked })} />Validation gate</label><button type="button" className="icon-button danger-text" aria-label={`Remove ${stage.name} stage`} disabled={stages.length <= 2} onClick={() => setStages((current) => current.filter((_, position) => position !== index))}><Trash2 size={16} /></button></div>{index < stages.length - 1 && <ArrowDown className="stage-editor-arrow" size={15} />}</div>)}</div>
    <button className="text-button" type="button" disabled={stages.length >= 10} onClick={() => setStages((current) => [...current, { name: `Stage ${current.length + 1}`, target_org_id: null, requires_approval: false, requires_check_only: false }])}><Plus size={15} />Add stage</button>
    <div className="modal-actions"><button className="button secondary" type="button" onClick={onClose}>Cancel</button><SubmitButton busy={busy} busyLabel="Saving pipeline…">Save pipeline</SubmitButton></div>
  </form></Modal>;
}
