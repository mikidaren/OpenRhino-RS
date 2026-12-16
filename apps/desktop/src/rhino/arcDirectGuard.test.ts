import { expect, it } from "vitest";
import { resolveCommandInput } from "./commands";
import { arcDirectGuard } from "./arcDirectGuard";

const run = (raw: string) => {
  const parsed = resolveCommandInput(raw);
  expect(parsed?.spec.name).toBe("Arc");
  return arcDirectGuard(parsed!);
};

it.each([
  "Arc", "Arc 2 1,2,3 90", "_Arc Radius=2 Center=1,2,3 Angle=90",
  "Arc Radius=0.002 Center=1e2,2,3 Angle=-45",
  "Arc Radius=2 StartAngle=30 endDeg=120 Segments=12",
])("preserves %s", command => expect(run(command)).toBe("legacy"));

it.each([
  "Arc 3Point", "Arc _StartPoint", "Arc ThroughPoint Radius=2 Angle=90",
  "Arc Center=Yes", "Arc Direction=CW",
])("does not silently interpret mode tokens as geometry: %s", command => {
  expect(run(command)).toBe("unsupported-mode");
});

it.each([
  "Arc Radius=2mm", "Arc Radius=2 ft", "Arc Radius=oops", "Arc Radius=-2",
  "Arc Radius=1e999", "Arc Radius=2 Center=1,,3", "Arc Radius=2 Angle=0",
  "Arc Radius=2 Radius=8", "Arc Radius=2 90 70", "Arc Radius=2 Unexpected=1",
])("refuses an argument that the legacy parser might ignore: %s", command => {
  expect(run(command)).toBe("invalid");
});
