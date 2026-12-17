import { Cloud, KeyRound, MoreHorizontal, Plus, RefreshCw, ShieldCheck, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { api } from '../lib/api';
import { formatDate } from '../lib/dates';
import type { Org } from '../types';
import { EmptyState, InlineError, OrgMark } from '../components/ui';

export default function OrgsPage({ orgs, onConnect, onChanged }: { orgs: Org[]; onConnect: () => void; onChanged: () => void }) {
  const [error, setError] = useState('');
  const disconnect = async (org: Org) => {
    if (!window.confirm(`Disconnect ${org.name}? Its local OAuth credentials will be deleted. Deployment history remains read-only.`)) return;
    try { await api.disconnectOrg(org.id); onChanged(); } catch (reason) { setError(String(reason)); }
  };
  return <div className="page"><div className="page-heading"><div><span className="eyebrow">ENVIRONMENTS</span><h1>Salesforce orgs</h1><p>Securely connect and manage every environment in your release process.</p></div><button className="button primary" onClick={onConnect}><Plus size={17} />Connect org</button></div>
    {error && <InlineError>{error}</InlineError>}
    <div className="security-strip"><ShieldCheck size={20} /><div><strong>Credentials stay on this device</strong><p>OAuth tokens use your operating system credential vault. Relay never stores them in its database.</p></div><KeyRound size={19} /></div>
    {orgs.length === 0 ? <EmptyState icon={<Cloud size={28} />} title="Connect your first org" description="Use a Salesforce connected app and OAuth to get started." action={<button className="button primary" onClick={onConnect}>Connect Salesforce</button>} /> : <div className="org-grid">{orgs.map((org) => <article className="org-card" key={org.id}><div className="org-card-top"><OrgMark name={org.name} type={org.org_type} /><span className={`org-type ${org.org_type}`}>{org.org_type}</span><button className="icon-button" aria-label={`Disconnect ${org.name}`} title="Disconnect org" onClick={() => void disconnect(org)}><MoreHorizontal size={19} /></button></div><h2>{org.name}</h2><p className="org-username">{org.username}</p><dl><div><dt>Instance</dt><dd>{new URL(org.instance_url).hostname}</dd></div><div><dt>Alias</dt><dd><code>{org.alias}</code></dd></div><div><dt>Last used</dt><dd>{formatDate(org.last_used_at)}</dd></div></dl><div className="org-card-footer"><span><span className="healthy-dot" />Connected</span><button className="text-button danger-text" onClick={() => void disconnect(org)}><Trash2 size={14} />Disconnect</button></div></article>)}</div>}
    <div className="org-help"><RefreshCw size={18} /><p><strong>Token expired?</strong> Relay refreshes OAuth sessions automatically when a refresh token is available. Otherwise, reconnect the org.</p></div>
  </div>;
}
