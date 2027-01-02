import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { App } from "@/App";
import { routes } from "@/routes";
import { mockBackend } from "@/test/backend";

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
    expect(await screen.findByRole("button", { name: "Start" })).toBeDisabled();
    await allow();
    await press("Start");
    expect(await screen.findByText("192.0.2.10")).toBeInTheDocument();
    expect(activityRequests).toEqual([
      { settings: { source: "own_server", url: "", username: "", keepDays: 7 }, password: null, isAllowed: true },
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
});
