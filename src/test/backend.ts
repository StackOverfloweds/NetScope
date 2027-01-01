import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  AppSettings, Device, DeviceCategory, KnownNetwork, NetworkSnapshot, ScanConfig, ScanProfile, ScanRequest, ScanSession,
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
  lastSeenAt: 1_700_000_000_000,
};

const topology: TopologyMap = {
  nodes: [
    { id: "device:1", kind: "device", label: "router.example", device: devices[0]!, category: "gateway", position: null },
    { id: "device:2", kind: "device", label: "192.0.2.30", device: devices[1]!, category: "unknown", position: null },
    { id: "hop:10.0.0.1", kind: "unknown_device", label: "10.0.0.1", device: null, category: "router", position: null },
    { id: "segment", kind: "segment", label: "Local network 192.0.2.0/24", device: null, category: "unknown", position: null },
  ],
  edges: (["device:1", "device:2"] as const).map((target) => ({
    id: `segment|${target}`,
    source: "segment",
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

interface Correction {
  deviceId: number;
  customName: string | null;
  category: DeviceCategory | null;
}

interface Options {
  failSave?: boolean;
  network?: NetworkSnapshot;
  networks?: KnownNetwork[];
  needsConfirmation?: boolean;
}

/** Stands in for the Rust side of the IPC boundary, and records what the UI asked for. */
export function mockBackend({
  failSave = false,
  network = networkSnapshot,
  networks = [knownNetwork],
  needsConfirmation = false,
}: Options = {}) {
  let settings: AppSettings = { theme: "system", selectedInterface: null, topologyStaleHours: 72, traceToInternet: true };
  let scan: ScanState | null = null;
  const requests: ScanRequest[] = [];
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
  return { requests, corrections, topologyCalls };
}
