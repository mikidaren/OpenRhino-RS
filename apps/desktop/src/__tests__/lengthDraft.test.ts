import { expect, it } from "vitest";
import { buildCatalog } from "../core/blueprint/catalog";
import { isLengthField, parseLengthDraft } from "../core/blueprint/lengthDraft";
import { roofCurveInputs } from "../core/blueprint/roofCurveModes";

it("limits deferred length commits to certified geometry dimensions, roof coordinates and the extrusion vector", () => {
  const pins = buildCatalog().flatMap(s => s.inputs
    .filter(p => isLengthField(s.kind, p.id)).map(p => s.kind + "." + p.id));
  expect(pins.sort()).toEqual([
    "curve.catenary.end", "curve.catenary.from", "curve.catenary.length",
    "curve.catenary.origin", "curve.catenary.sag", "curve.catenary.to",
    "curve.circle.radius", "curve.fillet_corners.radius",
    "curve.hyperbola.a", "curve.hyperbola.b", "curve.hyperbola.center", "curve.hyperbola.height", "curve.hyperbola.radius",
    "curve.parabola.center", "curve.parabola.height", "curve.parabola.length", "curve.parabola.origin", "curve.parabola.span",
    "curve.rectangle.depth", "curve.rectangle.width",
    "nurbs.sweep2.thickness",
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

it("commits explicit model units for displayed roof dimensions and coordinate components, not directions or parameters", () => {
  const catalog = buildCatalog();
  const modes = [
    { kind: "curve.catenary", mode: "sag", lengths: ["from", "to", "sag"] },
    { kind: "curve.catenary", mode: "length", lengths: ["origin", "end", "length"] },
    { kind: "curve.parabola", mode: "span", lengths: ["center", "span", "height"] },
    { kind: "curve.parabola", mode: "focus", lengths: ["center", "origin", "length"] },
    { kind: "curve.hyperbola", mode: "axes", lengths: ["center", "a", "b"] },
    { kind: "curve.hyperbola", mode: "xy", lengths: ["center", "radius", "height"] },
  ];
  for (const { kind, mode, lengths } of modes) {
    const spec = catalog.find(n => n.kind === kind)!;
    const pins = roofCurveInputs(spec.inputs, { id: "roof", kind, position: [0, 0], label: null,
      params: { mode: { kind: "String", value: mode } } });
    const lengthPins = pins.filter(p => isLengthField(kind, p.id));
    expect(lengthPins.map(p => p.id), mode).toEqual(lengths);
    for (const pin of lengthPins) {
      if (pin.pin_type === "Vec3") {
        expect(["-450mm", "2 m", "60cm"].map(parseLengthDraft)).toEqual([-.45, 2, .6]);
      } else {
        expect(pin.pin_type).toBe("Float");
        expect(parseLengthDraft("2500 mm")).toBe(2.5);
      }
    }
  }
  expect(parseLengthDraft("-300mm")).toBe(-.3); // signed parabolic rise
});

it("does not salvage numeric prefixes from invalid final lengths", () => {
  for (const s of ["450xx", "450mmm", "1e", "", "-", "NaN", "1e400mm"]) expect(parseLengthDraft(s)).toBeNull();
});
