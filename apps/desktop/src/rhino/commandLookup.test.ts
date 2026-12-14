import { expect, it } from "vitest";
import { findCommandSpec, RHINO_COMMAND_CATALOG } from "./commands";

it("preserves first match for every built-in name and alias, including collisions", () => {
  for (const spec of RHINO_COMMAND_CATALOG) {
    for (const value of [spec.name, ...spec.aliases]) {
      const key = value.trim().replace(/^_+/, "").replace(/[^a-zA-Z0-9]+$/, "").toLowerCase();
      const first = key ? RHINO_COMMAND_CATALOG.find(entry =>
        entry.name.toLowerCase() === key || entry.aliases.some(alias => alias.toLowerCase() === key),
      ) : null;
      expect(findCommandSpec("_" + value.toUpperCase())).toBe(first ?? null);
    }
  }
  expect(findCommandSpec("Box", { Box: "intermediateAlias", intermediateAlias: "Line" })?.name).toBe("Line");
  expect(findCommandSpec("Box")?.name).toBe("Box");
  expect(findCommandSpec("unknownToken")).toBeNull();
});
