import { expect, it } from "vitest";
import { formatPorts, parsePorts } from "./ports";

it("reads ports and ranges", () => {
  expect(parsePorts("80, 22 8000-8002,80")).toEqual([22, 80, 8000, 8001, 8002]);
  expect(parsePorts("")).toEqual([]);
});

it("refuses anything that is not a port", () => {
  for (const text of ["http", "0", "65536", "90-80", "22-", "-22", "1.5"]) expect(parsePorts(text)).toBeNull();
});

it("writes ranges that read back the same", () => {
  const ports = [22, 80, 8000, 8001, 8002, 65535];
  expect(formatPorts(ports)).toBe("22, 80, 8000-8002, 65535");
  expect(parsePorts(formatPorts(ports))).toEqual(ports);
});
