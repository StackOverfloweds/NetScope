import { beforeEach, expect, it } from "vitest";
import { useNotifications } from "./notifications";

beforeEach(() => useNotifications.setState({ items: [] }));

it("keeps only the newest notifications", () => {
  for (let i = 1; i <= 6; i++) useNotifications.getState().notify("info", `n${i}`);
  expect(useNotifications.getState().items.map((item) => item.message)).toEqual(["n3", "n4", "n5", "n6"]);
});

it("dismisses one notification", () => {
  const { notify } = useNotifications.getState();
  notify("info", "a");
  notify("error", "b");
  useNotifications.getState().dismiss(useNotifications.getState().items[0]!.id);
  expect(useNotifications.getState().items.map((item) => item.message)).toEqual(["b"]);
});
