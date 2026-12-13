import { expect, it } from "vitest";
import { buildCatalog } from "../core/blueprint/catalog";
import { isLengthField, parseLengthDraft } from "../core/blueprint/lengthDraft";

it("limits deferred length commits to native Rectangle, Circle, Box dimensions and the extrusion vector", () => {
  const pins = buildCatalog().flatMap(s => s.inputs
    .filter(p => isLengthField(s.kind, p.id)).map(p => s.kind + "." + p.id));
  expect(pins.sort()).toEqual([
    "curve.circle.radius", "curve.rectangle.depth", "curve.rectangle.width",
    "solid.box.depth", "solid.box.height", "solid.box.width", "solid.extrude.direction",
  ]);
});

it("converts complete units, preserving direction signs and bare metres", () => {
  for (const s of ["0.45", "450mm", "45 cm", ".45m", "4.5e2 MM"]) expect(parseLengthDraft(s)).toBe(.45);
  expect(parseLengthDraft("-450mm")).toBe(-.45);
  expect(parseLengthDraft("450")).toBe(450);
  expect(parseLengthDraft("12in")).toBeCloseTo(.3048);
  expect(parseLengthDraft("1 ft")).toBeCloseTo(.3048);
});

it("does not salvage numeric prefixes from invalid final lengths", () => {
  for (const s of ["450xx", "450mmm", "1e", "", "-", "NaN", "1e400mm"]) expect(parseLengthDraft(s)).toBeNull();
});
