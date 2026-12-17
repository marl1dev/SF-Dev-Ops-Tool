import { useEffect, useRef } from 'react';
import type { ReactNode } from 'react';
import { AlertCircle, Check, ChevronRight, LoaderCircle, X } from 'lucide-react';
import type { DeploymentStatus, OrgType, ScheduleStatus } from '../types';

export function StatusBadge({ status }: { status: DeploymentStatus | ScheduleStatus | ComparisonStatus }) {
  const label = status.replaceAll('_', ' ');
  const tone = ['succeeded', 'completed', 'active', 'unchanged'].includes(status) ? 'success'
    : ['failed', 'cancelled', 'missed', 'removed'].includes(status) ? 'danger'
      : ['deploying', 'retrieving', 'snapshotting', 'queued', 'running', 'changed'].includes(status) ? 'info'
        : 'warning';
  return <span className={`status-badge ${tone}`}><span className="status-dot" />{label}</span>;
}
type ComparisonStatus = 'added' | 'removed' | 'changed' | 'unchanged';

export function OrgMark({ name, type, small = false }: { name: string; type: OrgType; small?: boolean }) {
  return <span className={`org-mark ${type} ${small ? 'small' : ''}`} aria-hidden="true">{name.slice(0, 2).toUpperCase()}</span>;
}

export function Modal({ title, description, children, onClose, wide = false }: { title: string; description?: string; children: ReactNode; onClose: () => void; wide?: boolean }) {
  const dialogRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    const dialog = dialogRef.current;
    dialog?.querySelector<HTMLElement>('input, select, button, textarea')?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
      if (event.key !== 'Tab' || !dialog) return;
      const focusable = Array.from(dialog.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex="0"]'));
      const first = focusable[0];
      const last = focusable.at(-1);
      if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus(); }
      if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
    };
    document.addEventListener('keydown', onKeyDown);
    return () => { document.removeEventListener('keydown', onKeyDown); previous?.focus(); };
  }, [onClose]);
  return <div className="modal-backdrop" onMouseDown={(event) => { if (event.target === event.currentTarget) onClose(); }}>
    <div ref={dialogRef} className={`modal ${wide ? 'modal-wide' : ''}`} role="dialog" aria-modal="true" aria-labelledby="modal-title">
      <header className="modal-header"><div><h2 id="modal-title">{title}</h2>{description && <p>{description}</p>}</div><button className="icon-button" aria-label="Close dialog" onClick={onClose}><X size={20} /></button></header>
      {children}
    </div>
  </div>;
}

export function EmptyState({ icon, title, description, action }: { icon: ReactNode; title: string; description: string; action?: ReactNode }) {
  return <div className="empty-state"><div className="empty-icon">{icon}</div><h3>{title}</h3><p>{description}</p>{action}</div>;
}

export function InlineError({ children }: { children: ReactNode }) {
  return <div className="inline-error" role="alert"><AlertCircle size={17} /> <span>{children}</span></div>;
}

export function SubmitButton({ busy, children, busyLabel = 'Working…', className = 'button primary', onClick }: { busy: boolean; children: ReactNode; busyLabel?: string; className?: string; onClick?: () => void }) {
  return <button className={className} type="submit" disabled={busy} onClick={onClick}>{busy ? <><LoaderCircle className="spin" size={17} />{busyLabel}</> : children}</button>;
}

export function SuccessIcon() { return <span className="success-icon"><Check size={24} /></span>; }
export function Breadcrumb({ children }: { children: ReactNode }) { return <div className="breadcrumb">{children}<ChevronRight size={14} /></div>; }
