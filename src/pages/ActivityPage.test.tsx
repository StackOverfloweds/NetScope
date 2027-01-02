import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { App } from "@/App";
import { routes } from "@/routes";
import { activityReport, mockBackend } from "@/test/backend";

function open(path = "/activity") {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <App router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  );
}

const allow = async () => userEvent.click(await screen.findByRole("checkbox", { name: /I manage this network/ }));
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

describe("ActivityPage", () => {
  it("starts only after the user confirms, and tells which address to enter", async () => {
    const { activityRequests } = mockBackend();
    open();
    await userEvent.selectOptions(await screen.findByLabelText("Source"), "NetScope as DNS server");
    expect(await screen.findByRole("button", { name: "Start" })).toBeDisabled();
    await allow();
    await press("Start");
    expect(await screen.findByText("192.0.2.10")).toBeInTheDocument();
    expect(activityRequests).toEqual([
      { settings: { source: "own_server", interface: "", url: "", username: "", keepDays: 7 }, password: null, isAllowed: true },
    ]);
    await press("Stop");
    expect(await screen.findByRole("button", { name: "Start" })).toBeDisabled();
  });

  it("sends the password of Pi-hole only with the request", async () => {
    const { activityRequests } = mockBackend();
    open();
    await userEvent.selectOptions(await screen.findByLabelText("Source"), "Pi-hole");
    await userEvent.type(screen.getByLabelText("Address"), "http://192.0.2.5");
    await userEvent.type(screen.getByLabelText("Password"), "made-up");
    await allow();
    await press("Start");
    expect(activityRequests[0]).toMatchObject({ password: "made-up", settings: { url: "http://192.0.2.5" } });
    expect(JSON.stringify(activityRequests[0]!.settings)).not.toContain("made-up");
  });

  it("shows services and a log, and marks what it does not know", async () => {
    mockBackend();
    open();
    const services = within(await screen.findByRole("table", { name: "Services" }));
    expect(services.getByRole("row", { name: /YouTube Video 7 Now/ })).toBeInTheDocument();
    expect(services.getByRole("row", { name: /example\.com Unknown 2/ })).toBeInTheDocument();
    const log = within(screen.getByRole("list", { name: "Log" })).getAllByRole("listitem");
    expect(log[0]).toHaveTextContent(/now192\.0\.2\.77 used YouTube7 requests/);
  });

  it("filters by service, device and background", async () => {
    const { activityFilters } = mockBackend();
    open("/activity?device=192.0.2.77");
    await press("YouTube");
    await userEvent.click(screen.getByRole("checkbox", { name: /on their own/ }));
    expect(activityFilters.at(-1)).toEqual({ client: "192.0.2.77", label: "YouTube", withBackground: true });
    await userEvent.selectOptions(screen.getByLabelText("Device"), "All devices");
    expect(activityFilters.at(-1)).toEqual({ client: null, label: null, withBackground: true });
  });

  it("reads a mirror port and says when others are not visible", async () => {
    const { activityRequests } = mockBackend();
    open();
    await userEvent.selectOptions(await screen.findByLabelText("Source"), "Mirror port of a switch");
    await userEvent.selectOptions(screen.getByLabelText("Network card"), "tun0");
    await allow();
    await press("Start");
    expect(activityRequests[0]).toMatchObject({ password: null, settings: { source: "capture", interface: "tun0" } });
    expect(await screen.findByText(/Only the traffic of this computer is visible/)).toBeInTheDocument();
  });

  const gateway = {
    address: "192.0.2.1",
    rxBps: null,
    txBps: null,
    countsWrong: false,
    hasCopies: false,
    hasFlows: false,
    hasNames: false,
    isInUse: false,
  };
  const main = { ...gateway, address: "198.51.100.1", rxBps: 12_000_000, txBps: 900_000, isInUse: true };
  const routers = async () => within(await screen.findByRole("table", { name: "Your routers" }));

  it("finds all routers without an address, and says what none of them tells", async () => {
    const { activityRequests } = mockBackend({ running: { gateways: [{ ...gateway, countsWrong: true }, main] } });
    open();
    await allow();
    expect(screen.queryByLabelText("Router")).not.toBeInTheDocument();
    expect(screen.getByText(/streaming-server=192\.0\.2\.10/)).toBeInTheDocument();
    await press("Start");
    expect(activityRequests[0]).toMatchObject({ password: null, settings: { source: "gateway", url: "" } });
    const table = await routers();
    expect(table.getByRole("row", { name: /Nearest.*its counter does not work.*Not told/ })).toBeInTheDocument();
    expect(table.getByRole("row", { name: /198\.51\.100\.1.*shown below.*Download 12 Mbit\/s, upload 900 kbit\/s/ })).toBeInTheDocument();
    expect(screen.getByText(/other devices are not visible yet/)).toBeInTheDocument();
  });

  it("says unknown instead of zero, shows this computer, and offers DNS", async () => {
    const ownTraffic = { rxBps: 3_000_000, txBps: 40_000, rxBytes: 5_000_000, txBytes: 60_000 };
    const { activityRequests } = mockBackend({ running: { gateways: [gateway], ownTraffic, ownAddress: "192.0.2.10" } });
    open();
    await allow();
    await press("Start");
    expect(await screen.findByText(/^Unknown\. There may be traffic/)).toBeInTheDocument();
    expect(screen.queryByText(/No traffic yet|0\.0 kbit/)).not.toBeInTheDocument();
    const own = screen.getByText("This computer only").nextElementSibling;
    expect(own).toHaveTextContent("Download 3.0 Mbit/s, upload 40 kbit/s. Since the start: 5.0 MB received, 60 kB sent.");
    expect(screen.getByText(/devices have no Internet when NetScope is closed/)).toBeInTheDocument();
    await press("Switch to NetScope as DNS server");
    expect(activityRequests[1]).toMatchObject({ isAllowed: true, settings: { source: "own_server", keepDays: 7 } });
  });

  it("says why the switch to DNS failed", async () => {
    mockBackend({ running: { gateways: [gateway] }, failDns: true });
    open();
    await allow();
    await press("Start");
    await press("Switch to NetScope as DNS server");
    expect(await screen.findByText("Port 53 is not permitted")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Start" })).toBeInTheDocument();
  });

  it("does not invent a total, and needs no help once details arrive", async () => {
    mockBackend({ running: { gateways: [{ ...gateway, hasFlows: true, isInUse: true }] } });
    open();
    await allow();
    await press("Start");
    expect((await routers()).getByRole("row", { name: /Not Available Arriving \(NetFlow or IPFIX\) Only from server addresses/ })).toBeInTheDocument();
    expect(screen.queryByText(/streaming-server/)).not.toBeInTheDocument();
    expect(screen.queryByText(/not visible yet/)).not.toBeInTheDocument();
  });

  it("shows amounts, shares and current speeds", async () => {
    const use = { client: "192.0.2.77", label: "YouTube", category: "video" as const, rxBps: 8_000_000, txBps: 200_000 };
    mockBackend({
      running: { live: [use], seesOthers: true, gateways: [{ ...gateway, hasCopies: true, isInUse: true }] },
      report: {
        ...activityReport,
        hasTraffic: true,
        traffic: [0, 7_500_000, 0],
        devices: activityReport.devices.map((device) => ({ ...device, rxBytes: 7_000_000, txBytes: 500_000 })),
        services: activityReport.services.map((service, index) => ({ ...service, rxBytes: index === 0 ? 6_000_000 : 1_500_000 })),
      },
    });
    open();
    await allow();
    await press("Start");
    const live = within(await screen.findByRole("table", { name: "Right now" }));
    expect(live.getByRole("row", { name: "192.0.2.77 YouTube Video 8.0 Mbit/s 200 kbit/s" })).toBeInTheDocument();
    expect(screen.queryByText(/Only the traffic of this computer/)).not.toBeInTheDocument();
    const services = within(screen.getByRole("table", { name: "Services" }));
    expect(services.getByRole("row", { name: /YouTube Video 6\.0 MB 80% Now/ })).toBeInTheDocument();
    const devices = within(screen.getByRole("table", { name: "Busiest devices" }));
    expect(devices.getByRole("row", { name: "192.0.2.77 7.0 MB 500 kB 100%" })).toBeInTheDocument();
    const chart = within(screen.getByRole("table", { name: /^Traffic: All services/ }));
    expect(chart.getByRole("row", { name: /1\.0 Mbit\/s/ })).toBeInTheDocument();
  });
});
