import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { AppSettings, NetworkSnapshot } from "@/types/models";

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

/** Stands in for the Rust side of the IPC boundary. */
export function mockBackend({ failSave = false, network = networkSnapshot } = {}) {
  let settings: AppSettings = { theme: "system", selectedInterface: null };
  mockIPC(
    async (command, args) => {
      if (command === "get_settings") return settings;
      if (command === "get_network") {
        const chosen = settings.selectedInterface;
        return chosen ? { ...network, selection: { interfaceId: chosen, source: "user" } } : network;
      }
      if (command === "update_settings") {
        if (failSave) throw { code: "database_failure", message: "Disk is full", remediation: null };
        settings = (args as { settings: AppSettings }).settings;
        await emit("settings-changed", settings);
        return settings;
      }
      throw new Error(`unexpected command ${command}`);
    },
    { shouldMockEvents: true },
  );
}
