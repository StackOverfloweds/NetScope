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
    expect(navigation).toHaveLength(9);
    for (const { title } of navigation.filter((item) => item.path !== "/about")) {
      await userEvent.click(screen.getByRole("link", { name: title }));
      expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(title);
    }
  });

  it("shows no invented numbers on the dashboard", () => {
    mockBackend();
    renderApp();
    expect(screen.getAllByText("Not Implemented")).toHaveLength(10);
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
});
