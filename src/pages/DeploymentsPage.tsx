import { Plus, Rocket } from 'lucide-react';
import type { Deployment } from '../types';
import DeploymentTable from '../components/DeploymentTable';

export default function DeploymentsPage({ deployments, onDeploy, onChanged, history = false }: { deployments: Deployment[]; onDeploy: () => void; onChanged: () => void; history?: boolean }) {
  const visible = history ? deployments.filter((deployment) => ['succeeded', 'failed', 'cancelled', 'rolled_back'].includes(deployment.status)) : deployments;
  const awaiting = deployments.filter((deployment) => deployment.status === 'awaiting_approval').length;
  return <div className="page"><div className="page-heading"><div><span className="eyebrow">{history ? 'AUDIT TRAIL' : 'RELEASE ACTIVITY'}</span><h1>{history ? 'Deployment history' : 'Deployments'}</h1><p>{history ? 'A complete, exportable record of every release and validation.' : 'Monitor progress, review approvals, and recover with snapshots.'}</p></div><button className="button primary" onClick={onDeploy}><Plus size={17} />New deployment</button></div>
    {!history && awaiting > 0 && <div className="approval-banner"><Rocket size={19} /><span><strong>{awaiting} deployment{awaiting === 1 ? '' : 's'} awaiting approval.</strong> Review the component list before promoting.</span></div>}
    <section className="panel"><div className="panel-header"><div><h2>{history ? 'All completed activity' : 'All deployments'}</h2><p>{visible.length} records</p></div></div><DeploymentTable deployments={visible} onChanged={onChanged} /></section>
  </div>;
}
