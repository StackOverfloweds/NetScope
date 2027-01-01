import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { emit } from "@tauri-apps/api/event";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { App } from "@/App";
import { routes } from "@/routes";
import { mockBackend, runningMonitor } from "@/test/backend";

function open(path = "/monitoring") {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <App router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  );
}

const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

describe("MonitoringPage", () => {
  it("starts, pauses, goes on and stops", async () => {
    mockBackend();
    open();
    expect(await screen.findByText("Not running")).toBeInTheDocument();
    await press("Start");
    expect(await screen.findByText("82")).toBeInTheDocument();
    await press("Pause");
    expect(await screen.findByText("Paused")).toBeInTheDocument();
    await press("Resume");
    expect(await screen.findByText("Running")).toBeInTheDocument();
    await press("Stop");
    expect(await screen.findByText("Not running")).toBeInTheDocument();
    expect(screen.queryByText("82")).not.toBeInTheDocument();
  });

  it("shows gaps and losses, and never a zero for a missing answer", async () => {
    mockBackend();
    open();
    await press("Start");
    const table = await screen.findByRole("table", { name: /Response time: Internet, table/, hidden: true });
    const rows = within(table).getAllByRole("row", { hidden: true }).slice(1);
    expect(rows.map((row) => within(row).getAllByRole("cell", { hidden: true }).slice(1).map((cell) => cell.textContent))).toEqual([
      ["22 ms", "0%"],
      ["–", "100%"],
      ["20 ms", "0%"],
    ]);
  });

  it("watches the devices that the user chooses", async () => {
    const { monitored } = mockBackend();
    open();
    const [choice] = await screen.findAllByRole("checkbox");
    await userEvent.click(choice!);
    expect(monitored.size).toBe(1);
  });

  it("tells about an outage on every page", async () => {
    mockBackend();
    open("/about");
    await screen.findByRole("heading", { name: /About/ });
    await emit("monitor-changed", {
      ...runningMonitor,
      lastEvent: { isRecovery: false, target: "internet", deviceId: null, address: "1.1.1.1", occurredAt: 1_700_000_050_000, lastedMs: null },
    });
    expect(await screen.findByText("Internet (1.1.1.1) stopped answering.")).toBeInTheDocument();
  });
});

describe("Dashboard", () => {
  it("has no numbers until something is measured", async () => {
    mockBackend();
    open("/");
    expect(await screen.findByText(/Monitoring is not running/)).toBeInTheDocument();
    await emit("monitor-changed", runningMonitor);
    expect(await screen.findByText("82 of 100")).toBeInTheDocument();
    expect(screen.getByText("21 ms")).toBeInTheDocument();
    expect(screen.getByText("2%")).toBeInTheDocument();
    expect(screen.getByText("13 Mbit/s")).toBeInTheDocument();
  });
});

describe("Health limits", () => {
  it("are saved as numbers, and only when they are numbers", async () => {
    const { settings } = mockBackend();
    open("/settings");
    const limit = await screen.findByRole("textbox", { name: "Latency, excellent" });
    await userEvent.clear(limit);
    expect(screen.getByRole("button", { name: "Save limits" })).toBeDisabled();
    await userEvent.type(limit, "45");
    await userEvent.type(screen.getByLabelText(/Expected download speed/), "100");
    await press("Save limits");
    expect(settings().monitoring.latencyMs).toEqual({ excellent: 45, good: 60, fair: 120, poor: 250 });
    expect(settings().monitoring.expectedDownloadMbps).toBe(100);
  });
});
