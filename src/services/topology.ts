import { commands } from "@/types/bindings";
import type { ConnectionType, ExportFormat, Position, SnmpCredential } from "@/types/models";

export const topologyService = {
  map: (networkId: number) => commands.getTopology(networkId),
  update: (networkId: number, trace: boolean) => commands.updateTopology(networkId, trace),
  place: (networkId: number, node: string | null, position: Position | null) =>
    commands.placeTopologyNode(networkId, node, position),
  setLink: (networkId: number, a: number, b: number, connection: ConnectionType | null) =>
    commands.setTopologyLink(networkId, a, b, connection),
  snmpProfiles: () => commands.getSnmpProfiles(),
  addSnmpProfile: (name: string, credential: SnmpCredential) => commands.addSnmpProfile(name, credential),
  deleteSnmpProfile: (profileId: number) => commands.deleteSnmpProfile(profileId),
  assignSnmpProfile: (deviceId: number, profileId: number | null) => commands.assignSnmpProfile(deviceId, profileId),
  saveExport: (format: ExportFormat, content: string) => commands.saveExport(format, content),
};
