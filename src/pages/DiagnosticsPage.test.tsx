import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { App } from "@/App";
import { niceTop } from "@/features/diagnostics/PingChart";
import { routes } from "@/routes";
import { mockBackend } from "@/test/backend";

function open(path = "/diagnostics") {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <App router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  );
}

const choose = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const start = () => screen.getByRole("button", { name: "Start" });

describe("DiagnosticsPage", () => {
  it("explains where a problem is", async () => {
    mockBackend();
    open();
    expect(await screen.findByText("The problem is the Internet connection")).toBeInTheDocument();
    expect(screen.getByText("1.1.1.1 and 8.8.8.8 do not answer")).toBeInTheDocument();
  });

  it("pings the gateway unless told otherwise, and can be stopped", async () => {
    const { tests } = mockBackend();
    open();
    await choose("Ping");
    expect(await screen.findByDisplayValue("192.0.2.1")).toBeInTheDocument();
    await userEvent.click(start());
    expect(tests).toEqual([{ kind: "ping", target: "192.0.2.1", count: 20, intervalMs: 1000 }]);
    expect(await screen.findByText(/4 of 20 pings/)).toBeInTheDocument();
    expect(screen.getByText("25%")).toBeInTheDocument();
    const answers = within(screen.getByRole("figure")).getAllByRole("listitem", { hidden: true });
    expect(answers.map((item) => item.textContent)).toEqual(["1: 1.0 ms", "2: No answer", "3: 3.0 ms", "4: 4.0 ms"]);
    await choose("Stop");
    expect(await screen.findByText(/^Stopped/)).toBeInTheDocument();
  });

  it("starts with the device that was asked for", async () => {
    mockBackend();
    open("/diagnostics?target=192.0.2.30");
    expect(await screen.findByDisplayValue("192.0.2.30")).toBeInTheDocument();
  });

  it("does not use Measurement Lab without agreement", async () => {
    const { tests } = mockBackend();
    open();
    await choose("Internet speed");
    expect(start()).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: /public IP address/ }));
    await userEvent.click(start());
    expect(tests).toEqual([{ kind: "internet_speed", source: { type: "m_lab", acceptsPublication: true } }]);
    await choose("Stop");
    expect(screen.getByRole("checkbox", { name: /public IP address/ })).not.toBeChecked();
    expect(start()).toBeDisabled();
  });

  it("says when iperf3 is missing", async () => {
    mockBackend();
    open();
    await choose("LAN speed");
    expect(await screen.findByText("Unsupported:")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Other device"), "192.0.2.30");
    expect(start()).toBeDisabled();
  });
});

it("gives the chart a round scale", () => {
  expect([0.03, 0.4, 1, 1.2, 7, 48, 120].map(niceTop)).toEqual([0.1, 0.5, 1, 2, 10, 50, 200]);
});
