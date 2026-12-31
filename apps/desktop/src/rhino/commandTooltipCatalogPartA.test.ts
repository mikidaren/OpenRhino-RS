import { expect, it } from "vitest";
import { commandTooltipCatalogPartA } from "./commandTooltipCatalogPartA";
import { rhinoCommandCatalog } from "./commands";

const entries = new Map(commandTooltipCatalogPartA.map(entry => [entry.command, entry]));
const keyControls = [
  "Align", "Arc", "Array", "ArrayCrv", "ArrayLinear", "ArrayPolar", "Block", "BlockEdit",
  "BooleanDifference", "BooleanIntersection", "BooleanSplit", "BooleanUnion", "Box", "Cap",
  "Chamfer", "Circle", "ClippingDrawings", "ClippingSections", "Copy", "Curve", "Cylinder",
  "DimStyle", "DimContinue", "Dim", "DimAligned", "DimAngle", "DimDiameter", "DimRadius", "Dot", "DupBorder", "DupEdge",
  "Explode", "Extend", "ExtractIsoCurve", "ExtrudeCrv", "Fillet", "Group", "Hatch", "Hide",
  "Inset", "Insert", "InterpCrv", "Join", "Layers", "Leader", "Line", "Lock", "Loft",
];

it("covers the A–L priority set without duplicate command or cross-partition IDs", () => {
  expect(new Set([...entries.keys()].map(name => name.toLowerCase())).size).toBe(commandTooltipCatalogPartA.length);
  expect([...entries.keys()].every(name => /^[a-l]/i.test(name))).toBe(true);
  expect(commandTooltipCatalogPartA.filter(entry => entry.tier === "P0")).toHaveLength(51);
  for (const command of keyControls) expect(entries.get(command)?.tier, command).toBe("P0");
});

it("keeps runtime category and alias metadata compatible with canonical registrations", () => {
  const catalog = rhinoCommandCatalog({ authority: "exactV2" });
  const missing = [];
  for (const entry of entries.values()) {
    const spec = catalog.find(item => item.name === entry.command);
    if (!spec) { missing.push(entry.command); continue; }
    expect(entry.category, entry.command).toBe(spec.category);
    for (const alias of entry.aliases) expect(spec.aliases, entry.command).toContain(alias);
  }
  expect(missing).toEqual(["Layers"]);
  expect(entries.get("Curve")?.aliases).toContain("Crv");
  expect(entries.get("InterpCrv")?.aliases).not.toContain("Crv");
  expect(entries.get("InterpCrv")?.aliases).not.toContain("Curve");
});

it("provides short bilingual text with 2–4 ordered steps", () => {
  const han = /\p{Script=Han}/gu;
  const word = /[\p{L}\p{N}]+(?:['-][\p{L}\p{N}]+)*/gu;
  for (const entry of entries.values()) {
    const {zh, en} = entry;
    expect(zh.steps).toHaveLength(en.steps.length);
    expect(zh.steps.length).toBeGreaterThanOrEqual(2);
    expect(zh.steps.length).toBeLessThanOrEqual(4);
    for (const chunk of [zh.definition, zh.uses, ...zh.steps]) {
      expect(chunk.trim(), entry.command).not.toBe("");
      expect(chunk.match(han) ?? [], entry.command).not.toHaveLength(0);
      expect((chunk.match(han) ?? []).length, entry.command).toBeLessThanOrEqual(20);
    }
    for (const chunk of [en.definition, en.uses, ...en.steps]) {
      expect(chunk.trim(), entry.command).not.toBe("");
      expect((chunk.match(word) ?? []).length, entry.command).toBeLessThanOrEqual(18);
    }
  }
});

it("does not conflate control points, through points, array inputs, or object order", () => {
  expect(entries.get("Curve")?.en.definition).toMatch(/control points/i);
  expect(entries.get("InterpCrv")?.en.definition).toMatch(/through every picked point/i);
  expect(entries.get("Array")?.en.steps[1]).toMatch(/X, Y, and Z counts/);
  expect(entries.get("ArrayLinear")?.en.steps[2]).toMatch(/both reference points/);
  expect(entries.get("BooleanDifference")?.en.steps.slice(0, 2)).toEqual([
    "Select the base solids first and press Enter.", "Select the cutter solids second.",
  ]);
  expect(entries.get("Dot")?.en.steps).toEqual(["Type the text.", "Pick a 3D location in the viewport."]);
  expect(entries.get("Block")?.en.steps[1]).toMatch(/insertion base point/);
});
