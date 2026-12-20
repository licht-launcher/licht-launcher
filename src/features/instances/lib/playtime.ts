const MINUTE_SECONDS = 60;
const HOUR_SECONDS = 60 * MINUTE_SECONDS;

function count(value: number, unit: string): string {
  return value === 1 ? `1 ${unit}` : `${value} ${unit}s`;
}

/**
 * Label for the total time an instance has been played, e.g. "3 hours 12 minutes".
 * Returns null when nothing has been recorded yet.
 */
export function formatPlaytime(seconds: number): string | null {
  if (!Number.isFinite(seconds) || seconds <= 0) {
    return null;
  }
  if (seconds < MINUTE_SECONDS) {
    return "Less than a minute";
  }
  const hours = Math.floor(seconds / HOUR_SECONDS);
  const minutes = Math.floor((seconds % HOUR_SECONDS) / MINUTE_SECONDS);
  if (hours === 0) {
    return count(minutes, "minute");
  }
  return minutes === 0
    ? count(hours, "hour")
    : `${count(hours, "hour")} ${count(minutes, "minute")}`;
}
