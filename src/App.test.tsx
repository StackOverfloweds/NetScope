import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "./App";
import { navigation } from "./navigation";
import { routes } from "./routes";
import { useNotifications } from "./stores/notifications";
import { mockBackend, networkSnapshot } from "./test/backend";

function renderApp(path = "/") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <App router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  );
}

beforeEach(() => useNotifications.setState({ items: [] }));

describe("App", () => {
  it("opens every page from the menu", async () => {
    mockBackend();
    renderApp();
    expect(navigation).toHaveLength(10);
    for (const { title } of navigation.filter((item) => item.path !== "/about")) {
      await userEvent.click(screen.getByRole("link", { name: title }));
      await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(title));
    }
  });

  it("shows no invented numbers on the dashboard", async () => {
    mockBackend();
    renderApp();
    expect(await screen.findByText(/Monitoring is not running/)).toBeInTheDocument();
    expect(screen.queryByText("Packet loss")).not.toBeInTheDocument();
  });

  it("applies a theme once the backend confirms it", async () => {
    mockBackend();
    renderApp("/settings");
    await userEvent.click(await screen.findByRole("button", { name: "Dark" }));
    await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
    expect(screen.getByRole("button", { name: "Dark" })).toHaveAttribute("aria-pressed", "true");
  });

  it("keeps the old theme and says so when saving fails", async () => {
    mockBackend({ failSave: true });
    renderApp("/settings");
    await userEvent.click(await screen.findByRole("button", { name: "Dark" }));
    expect(await screen.findByText(/Settings were not saved. Disk is full/)).toBeInTheDocument();
    expect(document.documentElement).not.toHaveClass("dark");
  });

  it("explains a database problem", async () => {
    mockIPC(
      () => {
        throw { code: "database_unavailable", message: "The database could not be opened", remediation: "Free some space" };
      },
      { shouldMockEvents: true },
    );
    renderApp("/settings");
    expect(await screen.findByRole("alert")).toHaveTextContent("Free some space");
  });

  it("shows the real network on the dashboard", async () => {
    mockBackend();
    renderApp();
    const network = await screen.findByRole("region", { name: "Network" });
    expect(await within(network).findByText("Example WiFi")).toBeInTheDocument();
    expect(within(network).getByText("192.0.2.0/24")).toBeInTheDocument();
    expect(within(network).getByText("192.0.2.1")).toBeInTheDocument();
  });

  it("says so when nothing is connected", async () => {
    mockBackend({ network: { ...networkSnapshot, interfaces: [], selection: null } });
    renderApp();
    expect(await screen.findByText(/No connected Ethernet or WiFi interface/)).toBeInTheDocument();
  });

  it("switches to a VPN only when the user asks, and back to automatic", async () => {
    mockBackend();
    renderApp("/discovery");
    await userEvent.click(await screen.findByRole("button", { name: "tun0" }));
    expect(screen.getByText(/never chosen automatically/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Use this interface" }));
    const row = (name: string) => screen.getByRole("button", { name }).closest("tr")!;
    await waitFor(() => expect(within(row("tun0")).getByText("In use")).toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: "Choose automatically" }));
    await waitFor(() => expect(within(row("wlan0")).getByText("In use")).toBeInTheDocument());
  });

  it("follows network changes sent by the backend", async () => {
    mockBackend();
    renderApp("/discovery");
    await screen.findByRole("button", { name: "tun0" });
    await emit("network-changed", { ...networkSnapshot, interfaces: networkSnapshot.interfaces.slice(0, 1) });
    await waitFor(() => expect(screen.queryByRole("button", { name: "tun0" })).not.toBeInTheDocument());
  });

  it("shows missing details as Not Available and lists warnings", async () => {
    mockBackend({
      network: { ...networkSnapshot, warnings: [{ message: "WiFi is blocked", remediation: "Allow location access" }] },
    });
    renderApp("/discovery");
    await userEvent.click(await screen.findByRole("button", { name: "tun0" }));
    const details = screen.getByRole("region", { name: "Details of tun0" });
    expect(within(details).getAllByText("Not Available").length).toBeGreaterThan(0);
    expect(screen.getByRole("alert")).toHaveTextContent("Allow location access");
  });

  it("sends the chosen profile and range, and shows live progress until the scan can be stopped", async () => {
    const backend = mockBackend();
    renderApp("/discovery");
    await userEvent.type(await screen.findByLabelText("Range"), "192.0.2.0/25");
    await userEvent.selectOptions(screen.getByLabelText("Profile"), "Gentle");
    await userEvent.click(screen.getByRole("button", { name: "Start scan" }));
    expect(await screen.findByText(/1 of 126 addresses checked, 1 devices found/)).toBeInTheDocument();
    expect(backend.requests).toEqual([{ target: "192.0.2.0/25", profile: "Gentle", custom: null, largeRangeConfirmed: false }]);
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(await screen.findByText(/The scan was stopped/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start scan" })).toBeInTheDocument();
  });

  it("asks before scanning a large range", async () => {
    const backend = mockBackend({ needsConfirmation: true });
    renderApp("/discovery");
    await userEvent.click(await screen.findByRole("button", { name: "Start scan" }));
    await userEvent.click(await screen.findByRole("button", { name: "Scan this large range" }));
    await screen.findByRole("button", { name: "Stop" });
    expect(backend.requests.map((request) => request.largeRangeConfirmed)).toEqual([false, true]);
  });

  it("does not start with unreadable ports, and warns about port scans", async () => {
    const backend = mockBackend();
    renderApp("/discovery");
    await userEvent.selectOptions(await screen.findByLabelText("Profile"), "Custom");
    expect(screen.getByText(/can disturb medical/)).toBeInTheDocument();
    const ports = screen.getByLabelText("Ports");
    await userEvent.clear(ports);
    await userEvent.type(ports, "http");
    await userEvent.click(screen.getByRole("button", { name: "Start scan" }));
    expect(ports).toBeInvalid();
    expect(backend.requests).toEqual([]);
    await userEvent.clear(ports);
    await userEvent.type(ports, "80-81");
    await userEvent.click(screen.getByRole("button", { name: "Start scan" }));
    await screen.findByRole("button", { name: "Stop" });
    expect(backend.requests[0]?.custom?.ports).toEqual([80, 81]);
  });

  it("filters devices and explains an uncertain type", async () => {
    mockBackend();
    renderApp("/devices");
    const table = await screen.findByRole("table", { name: "Devices" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    await userEvent.type(screen.getByLabelText("Search"), "EXAMPLE PRINT");
    expect(within(table).getAllByRole("row")).toHaveLength(2);
    await userEvent.click(within(table).getByRole("button", { name: "192.0.2.30" }));
    const drawer = await screen.findByRole("dialog");
    expect(await within(drawer).findByText(/not enough to be sure/)).toBeInTheDocument();
    expect(within(drawer).getByText(/Network card by Example Printers/)).toBeInTheDocument();
  });

  it("saves the user's own name and type", async () => {
    const backend = mockBackend();
    renderApp("/devices");
    await userEvent.click(await screen.findByRole("button", { name: "192.0.2.30" }));
    const drawer = await screen.findByRole("dialog");
    await userEvent.type(await within(drawer).findByLabelText("Name"), " Front desk ");
    await userEvent.selectOptions(within(drawer).getByLabelText("Type"), "Printer");
    await userEvent.click(within(drawer).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(backend.corrections).toEqual([{ deviceId: 2, customName: "Front desk", category: "printer" }]),
    );
  });

  it("counts real devices on the dashboard, or says the network was never scanned", async () => {
    mockBackend();
    const { unmount } = renderApp();
    const card = async (label: string) => (await screen.findByRole("heading", { name: label })).parentElement!;
    expect(await card("Discovered devices")).toHaveTextContent("2");
    expect(await card("Offline devices")).toHaveTextContent("1");
    unmount();
    mockBackend({ networks: [] });
    renderApp();
    expect(await screen.findByText(/has not been scanned yet/)).toBeInTheDocument();
  });

  it("compares a scan with the previous one", async () => {
    mockBackend();
    renderApp("/history");
    expect(await screen.findByText("Missing since the previous scan (1)")).toBeInTheDocument();
    expect(screen.getByText("Also seen before (1)")).toBeInTheDocument();
  });

  it("shows the evidence for a device on the map, and says what is not known", async () => {
    mockBackend();
    renderApp("/topology?device=2");
    expect(await screen.findByText(/wired is not known/)).toBeInTheDocument();
    const connections = await screen.findByRole("region", { name: "Connections" });
    expect(connections).toHaveTextContent("Same local network, Strong");
    expect(connections).toHaveTextContent("ARP: Answers ARP directly");
  });

  it("adds a connection the user knows", async () => {
    const backend = mockBackend();
    renderApp("/topology?device=2");
    const form = await screen.findByRole("form", { name: "Add a connection" });
    await userEvent.selectOptions(within(form).getByLabelText("To"), "1");
    await userEvent.click(within(form).getByRole("button", { name: "Add" }));
    await waitFor(() =>
      expect(backend.topologyCalls).toContainEqual({ networkId: 1, a: 2, b: 1, connection: "ethernet" }),
    );
  });

  it("updates the map once after a scan, and only looks towards the Internet when allowed", async () => {
    const backend = mockBackend();
    renderApp("/topology");
    expect(await screen.findByText(/Only works on a network cable/)).toBeInTheDocument();
    expect(backend.topologyCalls).toEqual([{ networkId: 1, trace: true }]);
    const choice = screen.getByLabelText(/routers on the way/);
    await userEvent.click(choice);
    await waitFor(() => expect(choice).not.toBeChecked());
    await userEvent.click(screen.getByRole("button", { name: "Update map" }));
    await waitFor(() => expect(backend.topologyCalls).toHaveLength(2));
    expect(backend.topologyCalls[1]).toEqual({ networkId: 1, trace: false });
  });

  it("leads from the main router to a scan of its network", async () => {
    mockBackend();
    renderApp("/topology?device=2");
    await userEvent.selectOptions(await screen.findByLabelText("Device"), "hop:10.0.0.1");
    await userEvent.click(await screen.findByRole("link", { name: /10\.0\.0\.0\/24/ }));
    expect(await screen.findByLabelText("Range")).toHaveValue("10.0.0.0/24");
  });

  it("saves an SNMP profile and warns when the password cannot be kept", async () => {
    const backend = mockBackend();
    renderApp("/topology");
    await userEvent.click(await screen.findByRole("button", { name: "SNMP profiles" }));
    const form = await screen.findByRole("form", { name: "New profile" });
    await userEvent.type(within(form).getByLabelText("Name"), "Office");
    await userEvent.type(within(form).getByLabelText("Community"), "example");
    await userEvent.click(within(form).getByRole("button", { name: "Save profile" }));
    expect(await screen.findByText(/forgotten when NetScope closes/)).toBeInTheDocument();
    expect(backend.topologyCalls).toContainEqual({ name: "Office", credential: { version: "v2c", community: "example" } });
    expect(within(form).getByLabelText("Community")).toHaveValue("");
  });

  it("exports the map and says where it was saved", async () => {
    mockBackend();
    renderApp("/topology");
    await userEvent.click(await screen.findByRole("button", { name: "Export SVG" }));
    expect(await screen.findByText("Saved to /downloads/netscope-map-1.svg")).toBeInTheDocument();
  });
});
