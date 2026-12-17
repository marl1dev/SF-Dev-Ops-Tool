import { useMemo, useState } from 'react';
import { CalendarClock, Clock3, Globe2, RotateCcw } from 'lucide-react';
import { api } from '../lib/api';
import { toZonedInput, zonedDateTimeToUtc } from '../lib/dates';
import type { DeploymentRequest, Schedule, ScheduleInput } from '../types';
import { InlineError, SubmitButton } from './ui';

const commonTimeZones = ['America/Tegucigalpa', 'America/New_York', 'America/Chicago', 'America/Denver', 'America/Los_Angeles', 'America/Mexico_City', 'America/Sao_Paulo', 'Europe/London', 'Europe/Madrid', 'Europe/Berlin', 'Africa/Johannesburg', 'Asia/Dubai', 'Asia/Kolkata', 'Asia/Singapore', 'Asia/Tokyo', 'Australia/Sydney', 'UTC'];

interface Props {
  deployment: DeploymentRequest;
  initial?: Schedule;
  onScheduled: (message: string) => void;
  onCancel: () => void;
}

export default function ScheduleForm({ deployment, initial, onScheduled, onCancel }: Props) {
  const localZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const timeZones = useMemo(() => [...new Set([localZone, ...commonTimeZones])].sort(), [localZone]);
  const defaultDate = useMemo(() => new Date(Date.now() + 3_600_000).toISOString(), []);
  const [name, setName] = useState(initial?.name ?? `${deployment.description || 'Metadata deployment'} · scheduled`);
  const [timeZone, setTimeZone] = useState(initial?.timezone ?? localZone);
  const [dateTime, setDateTime] = useState(() => toZonedInput(initial?.run_at ?? defaultDate, initial?.timezone ?? localZone));
  const [catchUp, setCatchUp] = useState(String(initial?.catch_up_window_seconds ?? 86400));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const changeZone = (zone: string) => {
    try {
      const utc = zonedDateTimeToUtc(dateTime, timeZone);
      setDateTime(toZonedInput(utc.toISOString(), zone));
      setTimeZone(zone);
    } catch { setTimeZone(zone); }
  };

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setError('');
    try {
      if (!name.trim()) throw new Error('Give this schedule a descriptive name.');
      const runAt = zonedDateTimeToUtc(dateTime, timeZone);
      if (runAt.getTime() <= Date.now()) throw new Error('Choose a future date and time.');
      const input: ScheduleInput = { name: name.trim(), deployment, run_at: runAt.toISOString(), timezone: timeZone, catch_up_window_seconds: Number(catchUp) };
      setBusy(true);
      if (initial) await api.updateSchedule(initial.id, input); else await api.createSchedule(input);
      onScheduled(initial ? 'Schedule updated' : 'Deployment scheduled');
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally { setBusy(false); }
  };

  return <form className="schedule-form" onSubmit={submit}>
    <div className="schedule-intro"><span className="feature-icon"><CalendarClock size={21} /></span><div><h3>{initial ? 'Edit deployment schedule' : 'Choose a release window'}</h3><p>The deployment snapshot is stored locally and runs even if this form is closed. Relay must be running, or started within the catch-up window.</p></div></div>
    {error && <InlineError>{error}</InlineError>}
    <label className="field full"><span>Schedule name</span><input value={name} onChange={(event) => setName(event.target.value)} required maxLength={100} /></label>
    <div className="form-grid two">
      <label className="field"><span><Clock3 size={14} />Date and time</span><input type="datetime-local" value={dateTime} onChange={(event) => setDateTime(event.target.value)} required /></label>
      <label className="field"><span><Globe2 size={14} />Time zone</span><select value={timeZone} onChange={(event) => changeZone(event.target.value)}>{timeZones.map((zone) => <option key={zone}>{zone}</option>)}</select></label>
    </div>
    <label className="field full"><span><RotateCcw size={14} />Catch-up window after downtime</span><select value={catchUp} onChange={(event) => setCatchUp(event.target.value)}><option value="0">Do not run if missed</option><option value="3600">Run within 1 hour of the scheduled time</option><option value="21600">Run within 6 hours of the scheduled time</option><option value="86400">Run within 24 hours of the scheduled time</option><option value="604800">Run within 7 days of the scheduled time</option></select><small>If Relay opens after this window, the job is marked missed and requires review.</small></label>
    <div className="schedule-summary"><CalendarClock size={17} /><span>Runs once. The selected components, test settings, and orgs are captured when you save.</span></div>
    <div className="modal-actions"><button className="button secondary" type="button" onClick={onCancel} disabled={busy}>Back</button><SubmitButton busy={busy} busyLabel="Saving schedule…"><CalendarClock size={17} />{initial ? 'Save changes' : 'Schedule deployment'}</SubmitButton></div>
  </form>;
}
