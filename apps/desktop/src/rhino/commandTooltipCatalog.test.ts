import { describe, expect, it } from "vitest";
import { commandTooltipEntries, findCommandTooltipEntry } from "./commandTooltipCatalog";

describe("joined Rhino command help corpus", () => {
  it("preserves controls and through-point descriptions as separate authored commands", () => {
    const controls = findCommandTooltipEntry("Curve", "InterpCrv");
    const through = findCommandTooltipEntry("InterpCrv");
    expect(controls?.command).toBe("Curve");
    expect(through?.command).toBe("InterpCrv");
    expect(controls?.en.steps).not.toEqual(through?.en.steps);
    expect(findCommandTooltipEntry("IC", "InterpCrv")).toBe(through);
  });
  it("contains unique command identities and does not infer unsupported macro steps", () => {
    const ids = commandTooltipEntries.map(entry => entry.command.toLowerCase());
    expect(new Set(ids).size).toBe(ids.length);
    expect(findCommandTooltipEntry("Line _BothSides")).toBeUndefined();
  });
});
