import { useState } from 'react';
import { CheckCircle2, Download, MoreHorizontal, RotateCcw } from 'lucide-react';
import { api } from '../lib/api';
import { formatDate } from '../lib/dates';
import type { Deployment } from '../types';
import { EmptyState, InlineError, Modal, StatusBadge } from './ui';

export default function DeploymentTable({ deployments, onChanged, compact = false }: { deployments: Deployment[]; onChanged: () => void; compact?: boolean }) {
  const [log, setLog] = useState<{ deployment: Deployment; content: string } | null>(null);
  const [approval, setApproval] = useState<Deployment | null>(null);
  const [approver, setApprover] = useState('');
  const [note, setNote] = useState('');
  const [error, setError] = useState('');
  const openLog = async (deployment: Deployment) => {
    try { setLog({ deployment, content: await api.deploymentLog(deployment.id) }); }
    catch (reason) { setError(String(reason)); }
  };
  const downloadLog = () => {
    if (!log) return;
    const url = URL.createObjectURL(new Blob([log.content], { type: 'text/plain' }));
    const anchor = document.createElement('a'); anchor.href = url; anchor.download = `relay-${log.deployment.id}.log`; anchor.click();
    URL.revokeObjectURL(url);
  };
  const rollback = async (deployment: Deployment) => {
    if (!window.confirm(`Roll back “${deployment.description}” using its target snapshot? This starts a real deployment to ${deployment.target_org_name}.`)) return;
    try { await api.rollback(deployment.id); onChanged(); } catch (reason) { setError(String(reason)); }
  };
  const approve = async (event: React.FormEvent) => {
    event.preventDefault(); if (!approval) return;
    try { await api.approve(approval.id, approver, note); setApproval(null); setApprover(''); setNote(''); onChanged(); }
    catch (reason) { setError(String(reason)); }
  };
  return <>
    {error && <InlineError>{error}</InlineError>}
    {deployments.length === 0 ? <EmptyState icon={<CheckCircle2 size={26} />} title="No deployments yet" description="Your deployment status and audit history will appear here." /> : <div className="table-scroll"><table className={`data-table deployment-table ${compact ? 'compact' : ''}`}><thead><tr><th>Release</th><th>Route</th><th>Status</th><th>Components</th><th>Created</th><th><span className="sr-only">Actions</span></th></tr></thead><tbody>{deployments.map((deployment) => <tr key={deployment.id}>
      <td><button className="release-link" onClick={() => void openLog(deployment)}>{deployment.description}</button><small>{deployment.id.slice(0, 13)}{deployment.check_only ? ' · validation' : ''}</small></td>
      <td><span className="table-route">{deployment.source_org_name}<span>→</span>{deployment.target_org_name}</span></td>
      <td><StatusBadge status={deployment.status} />{deployment.error && <small className="error-preview" title={deployment.error}>{deployment.error}</small>}</td>
      <td>{deployment.components.length}</td><td>{formatDate(deployment.created_at)}</td>
      <td><div className="row-actions">{deployment.status === 'awaiting_approval' && <button className="button tiny primary" onClick={() => setApproval(deployment)}>Review</button>}{deployment.status === 'succeeded' && !deployment.check_only && deployment.rollback_path && <button className="icon-button" title="Roll back deployment" aria-label={`Roll back ${deployment.description}`} onClick={() => void rollback(deployment)}><RotateCcw size={16} /></button>}<button className="icon-button" title="View deployment log" aria-label={`View log for ${deployment.description}`} onClick={() => void openLog(deployment)}><MoreHorizontal size={18} /></button></div></td>
    </tr>)}</tbody></table></div>}
    {log && <Modal title="Deployment log" description={`${log.deployment.description} · ${log.deployment.id}`} onClose={() => setLog(null)} wide><div className="log-toolbar"><StatusBadge status={log.deployment.status} /><button className="button secondary" onClick={downloadLog}><Download size={16} />Download .log</button></div><pre className="log-view" tabIndex={0}>{log.content}</pre></Modal>}
    {approval && <Modal title="Approve deployment" description={approval.description} onClose={() => setApproval(null)}><form onSubmit={approve}><div className="approval-summary"><span>{approval.source_org_name} → {approval.target_org_name}</span><span>{approval.components.length} components · {approval.check_only ? 'validation only' : 'real deployment'}</span></div><label className="field full"><span>Your name</span><input value={approver} onChange={(event) => setApprover(event.target.value)} required autoComplete="name" /></label><label className="field full"><span>Approval note</span><textarea rows={3} value={note} onChange={(event) => setNote(event.target.value)} placeholder="Reviewed component list and validation results" /></label><div className="modal-actions"><button type="button" className="button secondary" onClick={() => setApproval(null)}>Cancel</button><button className="button primary" type="submit"><CheckCircle2 size={16} />Approve and deploy</button></div></form></Modal>}
  </>;
}
