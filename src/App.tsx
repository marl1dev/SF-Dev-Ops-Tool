import { useCallback, useEffect, useRef, useState } from 'react';
import { Bell, Boxes, CalendarClock, ChevronDown, CircleHelp, Cloud, GitBranch, GitCompareArrows, History, LayoutDashboard, LoaderCircle, Menu, Plus, Rocket, Settings, X } from 'lucide-react';
import { api, onDataChanged, onProgress } from './lib/api';
import type { MetadataComponent, Page, Schedule, WorkspaceData } from './types';
import ConnectOrgModal from './components/ConnectOrgModal';
import DeploymentWizard from './components/DeploymentWizard';
import OverviewPage from './pages/OverviewPage';
import OrgsPage from './pages/OrgsPage';
import ChangesPage from './pages/ChangesPage';
import PipelinesPage from './pages/PipelinesPage';
import DeploymentsPage from './pages/DeploymentsPage';
import SchedulesPage from './pages/SchedulesPage';

const navigation: { id: Page; label: string; icon: typeof LayoutDashboard }[] = [
  { id: 'overview', label: 'Overview', icon: LayoutDashboard },
  { id: 'orgs', label: 'Salesforce orgs', icon: Cloud },
  { id: 'changes', label: 'Compare changes', icon: GitCompareArrows },
  { id: 'pipelines', label: 'Pipelines', icon: GitBranch },
  { id: 'deployments', label: 'Deployments', icon: Rocket },
  { id: 'schedules', label: 'Schedules', icon: CalendarClock },
  { id: 'history', label: 'History & logs', icon: History },
];

type ModalState = { type: 'deploy'; components?: MetadataComponent[]; scheduleOnly?: boolean; schedule?: Schedule } | { type: 'connect' } | null;

export default function App() {
  const [page, setPage] = useState<Page>('overview');
  const [data, setData] = useState<WorkspaceData | null>(null);
  const [error, setError] = useState('');
  const [modal, setModal] = useState<ModalState>(null);
  const [toast, setToast] = useState('');
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const showToast = useCallback((message: string) => {
    setToast(message);
    if (toastTimer.current) clearTimeout(toastTimer.current);
    toastTimer.current = setTimeout(() => setToast(''), 4500);
  }, []);
  const loadData = useCallback(async () => {
    try {
      const [orgs, pipelines, deployments, schedules, stats, metadataGroups] = await Promise.all([
        api.listOrgs(), api.listPipelines(), api.listDeployments(), api.listSchedules(), api.stats(), api.metadataGroups(),
      ]);
      setData({ orgs, pipelines, deployments, schedules, stats, metadataGroups }); setError('');
    } catch (reason) { setError(String(reason)); }
  }, []);
  useEffect(() => { void loadData(); }, [loadData]);
  useEffect(() => onDataChanged(() => void loadData()), [loadData]);
  useEffect(() => onProgress((progress) => { if (['succeeded', 'failed'].includes(progress.status)) showToast(progress.message); void loadData(); }), [loadData, showToast]);
  useEffect(() => {
    const handler = (event: KeyboardEvent) => { if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'n') { event.preventDefault(); openDeployment(); } };
    window.addEventListener('keydown', handler); return () => window.removeEventListener('keydown', handler);
  });

  const navigate = (destination: Page) => { setPage(destination); setSidebarOpen(false); };
  const openDeployment = (components: MetadataComponent[] = [], scheduleOnly = false, schedule?: Schedule) => {
    if (!data || data.orgs.length < 2) { showToast('Connect at least two Salesforce orgs first.'); navigate('orgs'); return; }
    setModal({ type: 'deploy', components, scheduleOnly, schedule });
  };
  const complete = (message: string) => { setModal(null); showToast(message); void loadData(); };

  return <div className="app-shell">
    <a className="skip-link" href="#main-content">Skip to main content</a>
    {sidebarOpen && <button className="sidebar-scrim" aria-label="Close navigation" onClick={() => setSidebarOpen(false)} />}
    <aside className={`sidebar ${sidebarOpen ? 'open' : ''}`} aria-label="Primary navigation">
      <div className="brand"><span className="brand-mark"><Boxes size={22} /></span><span>relay<span className="brand-period">.</span></span><span className="brand-edition">DEVOPS</span></div>
      <button className="new-deployment-sidebar" onClick={() => openDeployment()}><Plus size={17} />New deployment<span>⌘ N</span></button>
      <nav><span className="nav-section-label">WORKSPACE</span>{navigation.slice(0, 4).map((item) => <NavItem key={item.id} item={item} current={page} onNavigate={navigate} />)}<span className="nav-section-label second">RELEASES</span>{navigation.slice(4).map((item) => <NavItem key={item.id} item={item} current={page} onNavigate={navigate} count={item.id === 'deployments' ? data?.deployments.filter((deployment) => ['deploying', 'retrieving', 'snapshotting', 'queued'].includes(deployment.status)).length : undefined} />)}</nav>
      <div className="sidebar-bottom"><div className="system-status"><span className="healthy-dot" /><div><strong>All systems ready</strong><span>Local scheduler active</span></div></div><button className="nav-item"><Settings size={18} /><span>Settings</span></button><div className="sidebar-user"><span className="user-avatar">RT</span><div><strong>Release team</strong><span>Local workspace</span></div><ChevronDown size={15} /></div></div>
    </aside>
    <div className="main-shell">
      <header className="topbar"><button className="icon-button mobile-menu" aria-label="Open navigation" onClick={() => setSidebarOpen(true)}><Menu size={20} /></button><div className="workspace-switch"><span className="workspace-dot" />Release workspace<ChevronDown size={14} /></div><div className="topbar-actions"><a href="https://developer.salesforce.com/docs/atlas.en-us.api_meta.meta/api_meta/" target="_blank" rel="noreferrer" className="icon-button" aria-label="Salesforce Metadata API documentation"><CircleHelp size={19} /></a><button className="icon-button notification-button" aria-label="Show notifications" onClick={() => showToast(data?.schedules.some((schedule) => schedule.status === 'active') ? 'You have upcoming scheduled deployments.' : 'You’re all caught up.')}><Bell size={19} /><span /></button><span className="topbar-avatar">RT</span></div></header>
      <main id="main-content" tabIndex={-1}>
        {error && <div className="fatal-error"><strong>Could not load the local workspace</strong><p>{error}</p><button className="button secondary" onClick={() => void loadData()}>Try again</button></div>}
        {!data && !error && <div className="loading-screen"><LoaderCircle className="spin" size={28} /><span>Loading your release workspace…</span></div>}
        {data && <>
          {page === 'overview' && <OverviewPage data={data} onNavigate={navigate} onDeploy={() => openDeployment()} onChanged={() => void loadData()} />}
          {page === 'orgs' && <OrgsPage orgs={data.orgs} onConnect={() => setModal({ type: 'connect' })} onChanged={() => void loadData()} />}
          {page === 'changes' && <ChangesPage orgs={data.orgs} groups={data.metadataGroups} onDeploy={(components) => openDeployment(components)} />}
          {page === 'pipelines' && <PipelinesPage pipelines={data.pipelines} orgs={data.orgs} onDeploy={() => openDeployment()} onChanged={() => void loadData()} />}
          {page === 'deployments' && <DeploymentsPage deployments={data.deployments} onDeploy={() => openDeployment()} onChanged={() => void loadData()} />}
          {page === 'schedules' && <SchedulesPage schedules={data.schedules} onNew={() => openDeployment([], true)} onEdit={(schedule) => openDeployment([], false, schedule)} onChanged={() => void loadData()} />}
          {page === 'history' && <DeploymentsPage deployments={data.deployments} onDeploy={() => openDeployment()} onChanged={() => void loadData()} history />}
        </>}
      </main>
    </div>
    {modal?.type === 'connect' && <ConnectOrgModal onClose={() => setModal(null)} onConnected={complete} />}
    {modal?.type === 'deploy' && data && <DeploymentWizard orgs={data.orgs} pipelines={data.pipelines} groups={data.metadataGroups} initialComponents={modal.components} initialSchedule={modal.schedule} scheduleOnly={modal.scheduleOnly} onClose={() => setModal(null)} onComplete={complete} />}
    {toast && <div className="toast" role="status"><span className="healthy-dot" />{toast}<button aria-label="Dismiss notification" onClick={() => setToast('')}><X size={16} /></button></div>}
  </div>;
}

function NavItem({ item, current, onNavigate, count }: { item: typeof navigation[number]; current: Page; onNavigate: (page: Page) => void; count?: number }) {
  const Icon = item.icon;
  return <button className={`nav-item ${current === item.id ? 'active' : ''}`} onClick={() => onNavigate(item.id)} aria-current={current === item.id ? 'page' : undefined}><Icon size={18} /><span>{item.label}</span>{count !== undefined && count > 0 && <span className="nav-count">{count}</span>}</button>;
}
