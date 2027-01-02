import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  ActivityFilter, ActivityReport, ActivityRequest, ActivityState, AppSettings, MonitorState, DiagnosticRequest, DiagnosticRun, Device, DeviceCategory, KnownNetwork, NetworkSnapshot, ScanConfig, ScanProfile, ScanRequest, ScanSession,
  ScanState, TopologyMap,
} from "@/types/models";

/** Test fixture only. Addresses come from the documentation range (RFC 5737). */
export const networkSnapshot: NetworkSnapshot = {
  interfaces: [
    {
      id: "wlan0",
      index: 2,
      name: "wlan0",
      description: null,
      kind: "wifi",
      status: "up",
      mac: "02:00:00:00:00:01",
      ipv4: [{ address: "192.0.2.10", prefixLength: 24, netmask: "255.255.255.0", network: "192.0.2.0/24" }],
      ipv6: [],
      gateways: ["192.0.2.1"],
      dnsServers: ["192.0.2.1"],
      dhcp: "enabled",
      mtu: 1500,
      wifi: { ssid: "Example WiFi", bssid: "02:00:00:00:00:02", signalPercent: 70, frequencyMhz: 5180 },
    },
    {
      id: "tun0",
      index: 3,
      name: "tun0",
      description: null,
      kind: "vpn",
      status: "up",
      mac: null,
      ipv4: [{ address: "198.51.100.5", prefixLength: 32, netmask: "255.255.255.255", network: "198.51.100.5/32" }],
      ipv6: [],
      gateways: [],
      dnsServers: [],
      dhcp: "unknown",
      mtu: 1280,
      wifi: null,
    },
  ],
  routes: [
    { destination: "0.0.0.0/0", gateway: "192.0.2.1", interfaceIndex: 2, interfaceName: "wlan0", metric: 600, table: 254 },
  ],
  selection: { interfaceId: "wlan0", source: "automatic" },
  warnings: [],
};

const config = (ports: number[]): ScanConfig => ({
  timeoutMs: 1000,
  retryCount: 1,
  concurrency: 64,
  rateLimitPps: 100,
  methods: ports.length > 0 ? ["arp", "icmp", "tcp_ports"] : ["arp", "icmp"],
  ports,
  excludes: [],
});

const profiles: ScanProfile[] = [
  { name: "Gentle", isBuiltin: true, config: config([]) },
  { name: "Standard", isBuiltin: true, config: config([]) },
  { name: "Detailed", isBuiltin: true, config: config([22, 80]) },
];

const device = (id: number, last: number, overrides: Partial<Device>): Device => ({
  id,
  networkId: 1,
  customName: null,
  hostname: null,
  hostnameSource: null,
  vendor: null,
  category: "unknown",
  categoryIsManual: false,
  detectedCategory: "unknown",
  categoryScore: 0,
  categoryEvidence: [],
  osName: null,
  osEvidence: null,
  status: "online",
  isThisComputer: false,
  lastRttUs: 1500,
  firstSeenAt: 1_700_000_000_000,
  lastSeenAt: 1_700_000_000_000,
  ips: [`192.0.2.${last}`],
  macs: [`02:00:00:00:00:${last}`],
  hasRandomizedMac: false,
  openPorts: [],
  ...overrides,
});

const devices = [
  device(1, 10, { hostname: "router.example", category: "gateway", detectedCategory: "gateway" }),
  device(2, 30, {
    vendor: "Example Printers",
    status: "offline",
    categoryEvidence: [{ kind: "vendor", category: "printer", points: 30, text: "Network card by Example Printers" }],
  }),
];

const session: ScanSession = {
  id: 7,
  networkId: 1,
  target: "192.0.2.0/24",
  config: config([]),
  status: "completed",
  startedAt: 1_700_000_000_000,
  finishedAt: 1_700_000_012_000,
  hostsTotal: 254,
  hostsProbed: 254,
  hostsFound: 1,
  error: null,
};

const knownNetwork: KnownNetwork = {
  id: 1,
  label: "Example WiFi",
  cidr: "192.0.2.0/24",
  gatewayIp: "192.0.2.1",
  gatewayMac: "02:00:00:00:00:02",
  lastScanAt: 1_700_000_000_000,
};

const topology: TopologyMap = {
  nodes: [
    { id: "device:1", kind: "device", label: "router.example", device: devices[0]!, category: "gateway", position: null },
    { id: "device:2", kind: "device", label: "192.0.2.30", device: devices[1]!, category: "unknown", position: null },
    { id: "hop:10.0.0.1", kind: "unknown_device", label: "10.0.0.1", device: null, category: "router", position: null },
  ],
  edges: (["device:2"] as const).map((target) => ({
    id: `device:1|${target}`,
    source: "device:1",
    target,
    connection: "l2_membership",
    isPhysical: false,
    confidence: "strong",
    isManual: false,
    isStale: false,
    hasConflict: false,
    sourcePort: null,
    targetPort: null,
    evidence: [{ method: "arp", text: "Answers ARP directly", observedAt: 1_700_000_000_000 }],
    firstSeenAt: 1_700_000_000_000,
    lastVerifiedAt: 1_700_000_000_000,
  })),
  notes: ["How the devices are wired is not known."],
};

const monitoring: AppSettings["monitoring"] = {
  intervalSeconds: 5,
  startsAutomatically: false,
  checksInternet: true,
  latencyMs: { excellent: 30, good: 60, fair: 120, poor: 250 },
  jitterMs: { excellent: 5, good: 15, fair: 30, poor: 60 },
  lossPercent: { excellent: 1, good: 3, fair: 6, poor: 15 },
  expectedDownloadMbps: null,
  keepDays: 365,
};

const activitySettings: AppSettings["activity"] = { source: "gateway", interface: "", url: "", username: "", keepDays: 7 };

const stoppedActivity: ActivityState = {
  isRunning: false,
  source: null,
  startedAt: null,
  networkId: null,
  ownAddress: null,
  dnsServer: null,
  requests: 0,
  live: [],
  seesOthers: false,
  gateways: [],
  ownTraffic: null,
  lastAt: null,
  warning: null,
};

const now = Date.now();
const phone = { client: "192.0.2.77", deviceId: null, requests: 9, rxBytes: 0, txBytes: 0, lastAt: now };

export const activityReport: ActivityReport = {
  from: now - 180_000,
  to: now,
  stepMs: 60_000,
  steps: [0, 7, 2],
  traffic: [0, 0, 0],
  hasTraffic: false,
  devices: [phone],
  services: [
    { label: "YouTube", category: "video", requests: 7, rxBytes: 0, txBytes: 0, lastAt: now, steps: [0, 7, 0], traffic: [0, 0, 0] },
    { label: "example.com", category: "unknown", requests: 2, rxBytes: 0, txBytes: 0, lastAt: now - 600_000, steps: [0, 0, 2], traffic: [0, 0, 0] },
  ],
  visits: [
    { client: phone.client, deviceId: null, label: "YouTube", category: "video", from: now - 120_000, to: now, requests: 7, rxBytes: 0, txBytes: 0 },
    { client: phone.client, deviceId: null, label: "example.com", category: "unknown", from: now - 700_000, to: now - 600_000, requests: 2, rxBytes: 0, txBytes: 0 },
  ],
};

const stoppedMonitor: MonitorState = {
  status: "stopped",
  startedAt: null,
  checkedAt: null,
  networkId: null,
  targets: [],
  rxBps: null,
  txBps: null,
  health: null,
  lastEvent: null,
  warning: null,
};

const noPings = { sent: 0, received: 0, minUs: null, avgUs: null, maxUs: null, jitterUs: null };

export const runningMonitor: MonitorState = {
  ...stoppedMonitor,
  status: "running",
  startedAt: 1_700_000_000_000,
  checkedAt: 1_700_000_060_000,
  networkId: 1,
  rxBps: 12_500_000,
  txBps: 800_000,
  targets: [
    { kind: "interface", deviceId: null, address: "wlan0", isUp: true, since: 1_700_000_000_000, lastUs: null, summary: noPings },
    { kind: "gateway", deviceId: null, address: "192.0.2.1", isUp: true, since: 1_700_000_000_000, lastUs: null, summary: noPings },
    {
      kind: "internet",
      deviceId: null,
      address: "1.1.1.1",
      isUp: true,
      since: 1_700_000_000_000,
      lastUs: 21_000,
      summary: { sent: 50, received: 49, minUs: 18_000, avgUs: 21_000, maxUs: 40_000, jitterUs: 2_000 },
    },
  ],
  health: {
    score: 82,
    rating: "good",
    factors: [
      { kind: "latency", rating: "excellent", score: 93, detail: "21.0 ms" },
      { kind: "packet_loss", rating: "good", score: 82, detail: "2.0%" },
    ],
  },
};

const historyPoints = [
  { at: 0, latencyUs: 20_000, maxLatencyUs: 30_000, lossPercent: 0, rxBps: 1_000_000, txBps: 200_000 },
  { at: 15_000, latencyUs: null, maxLatencyUs: null, lossPercent: 100, rxBps: 0, txBps: 0 },
  { at: 30_000, latencyUs: 22_000, maxLatencyUs: 22_000, lossPercent: 0, rxBps: 2_000_000, txBps: 100_000 },
];

const pingResult: DiagnosticRun["result"] = {
  kind: "ping",
  address: "192.0.2.1",
  planned: 20,
  intervalMs: 1000,
  repliesUs: [1000, null, 3000, 4000],
  summary: { sent: 4, received: 3, minUs: 1000, avgUs: 2666, maxUs: 4000, jitterUs: 1000 },
};

const checkRun: DiagnosticRun = {
  id: 3,
  request: { kind: "check" },
  status: "completed",
  startedAt: 1_700_000_000_000,
  finishedAt: 1_700_000_005_000,
  error: null,
  result: {
    kind: "check",
    steps: [
      { kind: "interface", outcome: "passed", detail: "wlan0 has the address 192.0.2.10" },
      { kind: "gateway", outcome: "passed", detail: "192.0.2.1 answered 5 of 5 pings" },
      { kind: "internet", outcome: "failed", detail: "1.1.1.1 and 8.8.8.8 do not answer" },
    ],
    verdict: "internet",
    gateway: { sent: 5, received: 5, minUs: 900, avgUs: 1100, maxUs: 1500, jitterUs: 200 },
    internet: null,
  },
};

interface Correction {
  deviceId: number;
  customName: string | null;
  category: DeviceCategory | null;
}

interface Options {
  /** What the activity looks like after the start. */
  running?: Partial<ActivityState>;
  report?: ActivityReport;
  failSave?: boolean;
  /** NetScope may not be a DNS server. */
  failDns?: boolean;
  network?: NetworkSnapshot;
  networks?: KnownNetwork[];
  needsConfirmation?: boolean;
  lanTool?: string | null;
}

/** Stands in for the Rust side of the IPC boundary, and records what the UI asked for. */
export function mockBackend({
  failSave = false,
  failDns = false,
  network = networkSnapshot,
  networks = [knownNetwork],
  needsConfirmation = false,
  lanTool = null,
  running = {},
  report = activityReport,
}: Options = {}) {
  let settings: AppSettings = { theme: "system", selectedInterface: null, topologyStaleHours: 72, traceToInternet: true, monitoring, activity: activitySettings };
  let scan: ScanState | null = null;
  let diagnostic: DiagnosticRun | null = null;
  let monitor: MonitorState = stoppedMonitor;
  let activity: ActivityState = stoppedActivity;
  const activityRequests: ActivityRequest[] = [];
  const activityFilters: ActivityFilter[] = [];
  const monitored = new Set<number>();
  const requests: ScanRequest[] = [];
  const tests: DiagnosticRequest[] = [];
  const corrections: Correction[] = [];
  const topologyCalls: unknown[] = [];

  const handlers: Record<string, (args: never) => unknown> = {
    get_settings: () => settings,
    update_settings: async (args: { settings: AppSettings }) => {
      if (failSave) throw { code: "database_failure", message: "Disk is full", remediation: null };
      settings = args.settings;
      await emit("settings-changed", settings);
      return settings;
    },
    get_network: () => {
      const chosen = settings.selectedInterface;
      return chosen ? { ...network, selection: { interfaceId: chosen, source: "user" } } : network;
    },
    get_scan_profiles: () => profiles,
    get_scan_state: () => scan,
    start_scan: async ({ request }: { request: ScanRequest }) => {
      requests.push(request);
      if (needsConfirmation && !request.largeRangeConfirmed) {
        throw { code: "scan_needs_confirmation", message: "Confirm this range", remediation: null };
      }
      scan = {
        scan: { ...session, status: "running", finishedAt: null, hostsTotal: 126, hostsProbed: 1 },
        phase: "finding_hosts",
        hosts: [],
        warnings: [],
      };
      await emit("scan-changed", scan);
      return scan;
    },
    cancel_scan: async () => {
      scan = { ...scan!, scan: { ...scan!.scan, status: "cancelled" } };
      await emit("scan-changed", scan);
      return null;
    },
    get_scans: () => [session],
    get_scan_detail: () => ({
      scan: session,
      devices: devices.slice(0, 1),
      comparedWith: 6,
      appeared: [],
      disappeared: devices.slice(1),
    }),
    get_networks: () => networks,
    get_devices: () => devices,
    get_device: ({ deviceId }: { deviceId: number }) => ({
      networkId: 1,
      device: devices.find((item) => item.id === deviceId),
      services: [],
      sightings: [],
      events: [],
    }),
    get_topology: () => topology,
    update_topology: (args: unknown) => {
      topologyCalls.push(args);
      return [{ name: "LLDP", outcome: "unavailable", message: "Only works on a network cable", remediation: null }];
    },
    set_topology_link: (args: unknown) => {
      topologyCalls.push(args);
      return null;
    },
    get_snmp_profiles: () => [],
    add_snmp_profile: (args: unknown) => {
      topologyCalls.push(args);
      return false;
    },
    get_diagnostic_state: () => diagnostic,
    get_diagnostic_runs: () => [checkRun],
    get_lan_speed_tool: () => lanTool,
    start_diagnostic: async ({ request }: { request: DiagnosticRequest }) => {
      tests.push(request);
      diagnostic = { ...checkRun, id: null, request, status: "running", finishedAt: null, result: pingResult };
      await emit("diagnostic-changed", diagnostic);
      return diagnostic;
    },
    cancel_diagnostic: async () => {
      diagnostic = { ...diagnostic!, status: "cancelled" };
      await emit("diagnostic-changed", diagnostic);
      return null;
    },
    get_monitor_state: () => monitor,
    start_monitoring: async () => {
      monitor = runningMonitor;
      await emit("monitor-changed", monitor);
      return monitor;
    },
    pause_monitoring: async () => {
      monitor = { ...monitor, status: "paused" };
      await emit("monitor-changed", monitor);
      return null;
    },
    stop_monitoring: async () => {
      monitor = stoppedMonitor;
      await emit("monitor-changed", monitor);
      return null;
    },
    get_monitor_history: () => ({ from: 0, to: 60_000, stepMs: 15_000, points: historyPoints }),
    get_monitor_events: () => [],
    get_monitored_devices: () => [...monitored],
    set_device_monitored: ({ deviceId, isMonitored }: { deviceId: number; isMonitored: boolean }) => {
      if (isMonitored) monitored.add(deviceId);
      else monitored.delete(deviceId);
      return null;
    },
    get_activity_state: () => activity,
    start_activity: async ({ request }: { request: ActivityRequest }) => {
      activityRequests.push(request);
      if (failDns && request.settings.source === "own_server") {
        throw { code: "activity_failed", message: "Port 53 is not permitted", remediation: null };
      }
      activity = { ...stoppedActivity, isRunning: true, source: request.settings.source, startedAt: 1_700_000_000_000, networkId: 1, ownAddress: "192.0.2.10", dnsServer: request.settings.source === "own_server" ? "192.0.2.10" : null, ...running };
      await emit("activity-changed", activity);
      return activity;
    },
    stop_activity: async () => {
      activity = stoppedActivity;
      await emit("activity-changed", activity);
      return null;
    },
    get_activity: ({ filter }: { filter: ActivityFilter }) => {
      activityFilters.push(filter);
      return report;
    },
    delete_activity: () => null,
    save_export: (args: { format: string }) => `/downloads/netscope-map-1.${args.format}`,
    correct_device: (args: Correction) => {
      corrections.push(args);
      return null;
    },
  };
  mockIPC(
    (command, args) => {
      const handler = handlers[command];
      if (!handler) throw new Error(`unexpected command ${command}`);
      return handler(args as never);
    },
    { shouldMockEvents: true },
  );
  return { requests, corrections, topologyCalls, tests, monitored, activityRequests, activityFilters, settings: () => settings };
}
