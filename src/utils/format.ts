const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export const formatTime = (milliseconds: number) => dateTime.format(milliseconds);

export function formatRtt(microseconds: number | null): string | null {
  if (microseconds === null) return null;
  const milliseconds = microseconds / 1000;
  if (milliseconds < 0.1) return "< 0.1 ms";
  return `${milliseconds < 10 ? milliseconds.toFixed(1) : Math.round(milliseconds)} ms`;
}

export function formatDuration(milliseconds: number): string {
  const seconds = Math.round(milliseconds / 1000);
  const pair = (big: number, bigUnit: string, small: number, smallUnit: string) =>
    small === 0 ? `${big} ${bigUnit}` : `${big} ${bigUnit} ${small} ${smallUnit}`;
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return pair(minutes, "min", seconds % 60, "s");
  const hours = Math.floor(minutes / 60);
  return hours < 48 ? pair(hours, "h", minutes % 60, "min") : pair(Math.floor(hours / 24), "days", hours % 24, "h");
}

function withUnit(value: number, units: string[]): string {
  let index = 0;
  while (value >= 1000 && index < units.length - 1) {
    value /= 1000;
    index++;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[index]}`;
}

export const formatSpeed = (bitsPerSecond: number) => withUnit(bitsPerSecond / 1000, ["kbit/s", "Mbit/s", "Gbit/s"]);
export const formatBytes = (bytes: number) => withUnit(bytes / 1000, ["kB", "MB", "GB"]);
