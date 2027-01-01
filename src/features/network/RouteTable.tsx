import { Table, Td, Th } from "@/components/ui/table";
import type { Route } from "@/types/models";

const isDefault = (route: Route) => route.destination === "0.0.0.0/0" || route.destination === "::/0";

export function RouteTable({ routes }: { routes: Route[] }) {
  // Only Linux has several routing tables.
  const hasTables = routes.some((route) => route.table !== null);
  return (
    <Table aria-label="Routing table">
      <thead>
        <tr>
          <Th>Destination</Th>
          <Th>Gateway</Th>
          <Th>Interface</Th>
          <Th className="text-right">Metric</Th>
          {hasTables && <Th className="text-right">Table</Th>}
        </tr>
      </thead>
      <tbody>
        {routes.map((route, index) => (
          <tr key={index}>
            <Td>
              {route.destination}
              {isDefault(route) && <span className="text-muted-foreground"> (default)</span>}
            </Td>
            <Td>{route.gateway ?? "Directly connected"}</Td>
            <Td>{route.interfaceName ?? "Unknown"}</Td>
            <Td className="text-right">{route.metric}</Td>
            {hasTables && <Td className="text-right">{route.table === 254 ? "main" : route.table}</Td>}
          </tr>
        ))}
      </tbody>
    </Table>
  );
}
