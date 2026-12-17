import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ScheduleForm from './ScheduleForm';
import { toZonedInput } from '../lib/dates';
import type { DeploymentRequest } from '../types';

const createSchedule = vi.fn();
vi.mock('../lib/api', () => ({ api: { createSchedule: (...args: unknown[]) => createSchedule(...args), updateSchedule: vi.fn() } }));

const deployment: DeploymentRequest = {
  source_org_id: 'dev', target_org_id: 'qa', pipeline_id: null, description: 'Billing release',
  components: [{ type: 'ApexClass', name: 'BillingService' }], test_level: 'run_local_tests', specified_tests: [], check_only: true,
};

describe('ScheduleForm', () => {
  beforeEach(() => { createSchedule.mockReset(); createSchedule.mockResolvedValue({}); });

  it('saves a UTC instant, selected zone, and catch-up policy', async () => {
    const user = userEvent.setup();
    const onScheduled = vi.fn();
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    const localTime = toZonedInput(new Date(Date.now() + 86_400_000).toISOString(), zone);
    render(<ScheduleForm deployment={deployment} onScheduled={onScheduled} onCancel={vi.fn()} />);
    await user.clear(screen.getByLabelText('Schedule name'));
    await user.type(screen.getByLabelText('Schedule name'), 'Nightly QA validation');
    await user.clear(screen.getByLabelText('Date and time'));
    await user.type(screen.getByLabelText('Date and time'), localTime);
    await user.selectOptions(screen.getByLabelText(/Catch-up window after downtime/), '3600');
    await user.click(screen.getByRole('button', { name: 'Schedule deployment' }));
    await waitFor(() => expect(createSchedule).toHaveBeenCalledOnce());
    const input = createSchedule.mock.calls[0][0];
    expect(input.name).toBe('Nightly QA validation');
    expect(input.timezone).toBe(zone);
    expect(input.catch_up_window_seconds).toBe(3600);
    expect(new Date(input.run_at).getTime()).toBeGreaterThan(Date.now());
    expect(onScheduled).toHaveBeenCalledWith('Deployment scheduled');
  });

  it('shows validation feedback instead of scheduling a past job', async () => {
    const user = userEvent.setup();
    render(<ScheduleForm deployment={deployment} onScheduled={vi.fn()} onCancel={vi.fn()} />);
    await user.clear(screen.getByLabelText('Date and time'));
    await user.type(screen.getByLabelText('Date and time'), '2020-01-01T10:00');
    await user.click(screen.getByRole('button', { name: 'Schedule deployment' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Choose a future date and time');
    expect(createSchedule).not.toHaveBeenCalled();
  });
});
