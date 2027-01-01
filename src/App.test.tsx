import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter } from "react-router";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "./App";
import { navigation } from "./navigation";
import { routes } from "./routes";
import { useNotifications } from "./stores/notifications";
import type { AppSettings } from "./types/bindings";

function renderApp(path = "/") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <App router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  );
}

/** Stands in for the Rust side of the IPC boundary. */
function mockBackend({ failSave = false } = {}) {
  let settings: AppSettings = { theme: "system" };
  mockIPC(
    async (command, args) => {
      if (command === "get_settings") return settings;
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
    expect(screen.getAllByText("Not Implemented")).toHaveLength(13);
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
});
