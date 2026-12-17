const formatterCache = new Map<string, Intl.DateTimeFormat>();

function formatter(timeZone: string) {
  if (!formatterCache.has(timeZone)) {
    formatterCache.set(timeZone, new Intl.DateTimeFormat('en-US', {
      timeZone,
      year: 'numeric', month: '2-digit', day: '2-digit',
      hour: '2-digit', minute: '2-digit', second: '2-digit',
      hourCycle: 'h23',
    }));
  }
  return formatterCache.get(timeZone)!;
}

function partsAsUtc(date: Date, timeZone: string): number {
  const parts = Object.fromEntries(formatter(timeZone).formatToParts(date).map((part) => [part.type, part.value]));
  return Date.UTC(Number(parts.year), Number(parts.month) - 1, Number(parts.day), Number(parts.hour), Number(parts.minute), Number(parts.second));
}

export function zonedDateTimeToUtc(localValue: string, timeZone: string): Date {
  const local = new Date(localValue);
  if (Number.isNaN(local.getTime())) throw new Error('Enter a valid date and time.');
  const desiredWallClock = Date.UTC(local.getFullYear(), local.getMonth(), local.getDate(), local.getHours(), local.getMinutes());
  let guess = desiredWallClock;
  for (let iteration = 0; iteration < 3; iteration += 1) {
    const offset = partsAsUtc(new Date(guess), timeZone) - guess;
    guess = desiredWallClock - offset;
  }
  const result = new Date(guess);
  if (partsAsUtc(result, timeZone) !== desiredWallClock) {
    throw new Error('That local time does not exist because of a daylight-saving transition. Choose another time.');
  }
  return result;
}

export function toZonedInput(iso: string, timeZone: string): string {
  const wallClock = partsAsUtc(new Date(iso), timeZone);
  return new Date(wallClock).toISOString().slice(0, 16);
}

export function formatDate(iso: string | null, options?: Intl.DateTimeFormatOptions): string {
  if (!iso) return '—';
  return new Intl.DateTimeFormat(undefined, options ?? { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(new Date(iso));
}

export function relativeTime(iso: string): string {
  const difference = new Date(iso).getTime() - Date.now();
  const absolute = Math.abs(difference);
  const value = absolute >= 86_400_000 ? Math.round(difference / 86_400_000)
    : absolute >= 3_600_000 ? Math.round(difference / 3_600_000)
      : Math.round(difference / 60_000);
  const unit = absolute >= 86_400_000 ? 'day' : absolute >= 3_600_000 ? 'hour' : 'minute';
  return new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' }).format(value, unit);
}
