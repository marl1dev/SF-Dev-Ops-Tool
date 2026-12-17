import { useState } from 'react';
import { ArrowRight, GitCompareArrows, LoaderCircle, Rocket } from 'lucide-react';
import { api } from '../lib/api';
import type { Comparison, MetadataComponent, MetadataGroups, Org } from '../types';
import MetadataPicker from '../components/MetadataPicker';
import { EmptyState, InlineError, StatusBadge } from '../components/ui';

export default function ChangesPage({ orgs, groups, onDeploy }: { orgs: Org[]; groups: MetadataGroups; onDeploy: (components: MetadataComponent[]) => void }) {
  const [source, setSource] = useState(orgs[0]?.id ?? '');
  const [target, setTarget] = useState(orgs[1]?.id ?? '');
  const [selected, setSelected] = useState<MetadataComponent[]>([]);
  const [comparisons, setComparisons] = useState<Comparison[]>([]);
  const [filter, setFilter] = useState('changes');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const compare = async () => {
    if (source === target) { setError('Choose two different orgs.'); return; }
    if (selected.length === 0) { setError('Select at least one component to compare.'); return; }
    setBusy(true); setError('');
    try { setComparisons(await api.compareOrgs(source, target, selected)); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  };
  const visible = comparisons.filter((item) => filter === 'all' || item.status !== 'unchanged');
  return <div className="page"><div className="page-heading"><div><span className="eyebrow">METADATA DIFF</span><h1>Compare changes</h1><p>Inspect exactly what differs before creating a deployment package.</p></div><button className="button primary" disabled={selected.length === 0} onClick={() => onDeploy(selected)}><Rocket size={17} />Deploy selected <span className="button-count">{selected.length}</span></button></div>
    <section className="panel compare-panel"><div className="compare-route"><label className="field"><span>Source org</span><select value={source} onChange={(event) => { setSource(event.target.value); setComparisons([]); }}>{orgs.map((org) => <option key={org.id} value={org.id}>{org.name}</option>)}</select></label><span className="compare-icon"><GitCompareArrows size={21} /></span><label className="field"><span>Target org</span><select value={target} onChange={(event) => { setTarget(event.target.value); setComparisons([]); }}>{orgs.map((org) => <option key={org.id} value={org.id}>{org.name}</option>)}</select></label><button className="button primary compare-button" onClick={() => void compare()} disabled={busy || selected.length === 0}>{busy ? <LoaderCircle size={17} className="spin" /> : <GitCompareArrows size={17} />}{busy ? 'Comparing…' : 'Compare selected'}</button></div>
      {error && <InlineError>{error}</InlineError>}
      <div className="compare-workspace"><div className="compare-picker"><MetadataPicker groups={groups} sourceOrgId={source} selected={selected} onChange={(components) => { setSelected(components); setComparisons([]); }} /></div><div className="comparison-results"><div className="results-header"><div><h2>Differences</h2><p>{comparisons.length ? `${comparisons.filter((item) => item.status !== 'unchanged').length} changes detected` : 'Run a comparison to inspect changes'}</p></div>{comparisons.length > 0 && <div className="segmented-control"><button className={filter === 'changes' ? 'active' : ''} onClick={() => setFilter('changes')}>Changes</button><button className={filter === 'all' ? 'active' : ''} onClick={() => setFilter('all')}>All</button></div>}</div>
        {comparisons.length === 0 ? <EmptyState icon={<GitCompareArrows size={27} />} title="Ready to compare" description="Select metadata, then compare the source and target versions." /> : <div className="comparison-list">{visible.map((item) => <div className="comparison-row" key={`${item.metadata_type}-${item.name}`}><StatusBadge status={item.status} /><div><strong>{item.name}</strong><span>{item.metadata_type}</span></div><ArrowRight size={16} /></div>)}{visible.length === 0 && <EmptyState icon={<GitCompareArrows size={27} />} title="No differences" description="The selected metadata is identical in both orgs." />}</div>}
      </div></div>
    </section>
  </div>;
}
