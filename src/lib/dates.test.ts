import { describe, expect, it } from 'vitest';
import { toZonedInput, zonedDateTimeToUtc } from './dates';

describe('zonedDateTimeToUtc', () => {
  it('converts a wall-clock time using the selected IANA time zone', () => {
    expect(zonedDateTimeToUtc('2026-12-20T09:30', 'America/New_York').toISOString()).toBe('2026-12-20T14:30:00.000Z');
    expect(zonedDateTimeToUtc('2026-12-20T09:30', 'America/Tegucigalpa').toISOString()).toBe('2026-12-20T15:30:00.000Z');
  });

  it('accounts for daylight-saving offsets', () => {
    expect(zonedDateTimeToUtc('2026-07-15T09:30', 'America/New_York').toISOString()).toBe('2026-07-15T13:30:00.000Z');
  });

  it('rejects a local time in a daylight-saving gap', () => {
    expect(() => zonedDateTimeToUtc('2026-03-08T02:30', 'America/New_York')).toThrow(/does not exist/);
  });

  it('round-trips an instant for editing in the same zone', () => {
    const value = toZonedInput('2026-12-20T14:30:00.000Z', 'America/New_York');
    expect(value).toBe('2026-12-20T09:30');
  });
});
