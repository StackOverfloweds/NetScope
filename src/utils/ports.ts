/** Reads "22, 80, 8000-8010". Returns `null` if any part is not a port. */
export function parsePorts(text: string): number[] | null {
  const ports = new Set<number>();
  for (const part of text.split(/[\s,]+/).filter(Boolean)) {
    const match = /^(\d{1,5})(?:-(\d{1,5}))?$/.exec(part);
    if (!match) return null;
    const first = Number(match[1]);
    const last = Number(match[2] ?? match[1]);
    if (first < 1 || last > 65535 || first > last) return null;
    for (let port = first; port <= last; port++) ports.add(port);
  }
  return [...ports].sort((a, b) => a - b);
}

export function formatPorts(ports: number[]): string {
  const parts: string[] = [];
  for (let i = 0; i < ports.length; i++) {
    const start = ports[i]!;
    while (ports[i + 1] === ports[i]! + 1) i++;
    parts.push(ports[i] === start ? `${start}` : `${start}-${ports[i]}`);
  }
  return parts.join(", ");
}
