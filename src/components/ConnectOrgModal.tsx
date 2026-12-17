import { useState } from 'react';
import { Cloud, ExternalLink, KeyRound } from 'lucide-react';
import { api } from '../lib/api';
import type { OrgType } from '../types';
import { InlineError, Modal, SubmitButton } from './ui';

export default function ConnectOrgModal({ onClose, onConnected }: { onClose: () => void; onConnected: (message: string) => void }) {
  const [name, setName] = useState('');
  const [loginUrl, setLoginUrl] = useState('https://test.salesforce.com');
  const [clientId, setClientId] = useState('');
  const [orgType, setOrgType] = useState<OrgType>('sandbox');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const submit = async (event: React.FormEvent) => {
    event.preventDefault(); setBusy(true); setError('');
    try { await api.connectOrg({ name, login_url: loginUrl, client_id: clientId, org_type: orgType }); onConnected('Salesforce org connected'); }
    catch (reason) { setError(String(reason)); setBusy(false); }
  };
  return <Modal title="Connect a Salesforce org" description="Authenticate securely with OAuth 2.0 and PKCE." onClose={onClose}>
    <form className="connect-form" onSubmit={submit}>
      <div className="connect-illustration"><Cloud size={25} /><span>Salesforce</span><KeyRound size={18} /></div>
      {error && <InlineError>{error}</InlineError>}
      <label className="field full"><span>Display name</span><input value={name} onChange={(event) => setName(event.target.value)} placeholder="e.g. QA Sandbox" required /></label>
      <div className="form-grid two"><label className="field"><span>Org type</span><select value={orgType} onChange={(event) => { const type = event.target.value as OrgType; setOrgType(type); setLoginUrl(type === 'production' || type === 'developer' ? 'https://login.salesforce.com' : 'https://test.salesforce.com'); }}><option value="sandbox">Sandbox</option><option value="production">Production</option><option value="developer">Developer edition</option><option value="scratch">Scratch org</option></select></label><label className="field"><span>Login URL</span><input type="url" value={loginUrl} onChange={(event) => setLoginUrl(event.target.value)} required /></label></div>
      <label className="field full"><span>Connected app client ID</span><input value={clientId} onChange={(event) => setClientId(event.target.value)} placeholder="3MVG9…" required /><small>Use an external client app with OAuth enabled, the <code>api</code> and <code>refresh_token</code> scopes, PKCE, and callback URL <code>http://127.0.0.1:1717/oauth/callback</code>.</small></label>
      <a className="documentation-link" href="https://help.salesforce.com/s/articleView?id=sf.connected_app_create.htm" target="_blank" rel="noreferrer">Salesforce connected app setup<ExternalLink size={14} /></a>
      <div className="security-note"><KeyRound size={17} /><span>Your browser completes sign-in. Relay stores tokens in the operating system credential vault, never in SQLite.</span></div>
      <div className="modal-actions"><button type="button" className="button secondary" onClick={onClose} disabled={busy}>Cancel</button><SubmitButton busy={busy} busyLabel="Waiting for Salesforce…">Continue to Salesforce<ExternalLink size={16} /></SubmitButton></div>
    </form>
  </Modal>;
}
