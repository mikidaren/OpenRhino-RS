import { describe, expect, it } from "vitest";
import { findCommandTooltipEntry } from "./commandTooltipCatalog";
import { toolIconHelp } from "./toolIconHelp";
import { leftToolbarCatalogPartA } from "./leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "./leftToolbarCatalogPartB";
import { RIBBON_GROUPS, DISPLAY_MODES } from "./toolbarConfig";
import { RHINO_RIGHT_PANELS, TOMO_RIGHT_EXTENSIONS } from "../components/rhinoRightPanelRegistry";

function definitions(command: string) {
  const detailed = findCommandTooltipEntry(command);
  return detailed ? [detailed.en.definition, detailed.zh.definition] : toolIconHelp(command);
}

describe("tool icon help coverage", () => {
  it("has bilingual definitions for every ribbon command, mode and exact injection", () => {
    const names = new Set([...Object.values(RIBBON_GROUPS).flatMap(groups => groups.flatMap(g => g.commands)),
      ...DISPLAY_MODES.map(mode => mode.command), "FilletEdgeChain", "VariableFilletEdge", "ShellWithOpenings", "SplitHeightfieldByPlane", "DoorwayDifference", "Make2DSVG", "Make2DDXF", "ExportNative3DM", "NurbsCurve", "Offset2D", "Trim2D", "Fillet2D", "Chamfer2D", "JoinCurves", "OffsetFace", "MoveEdge", "CutOpening", "OffsetSolid", "Plane3Point", "PlaneVertical", "ExtrudeCrvSolid", "Open", "Save", "Grasshopper", "Build", "ImportCAD", "ExportDXF", "New", "SuperLine"]);
    for (const name of names) {
      const copy = definitions(name);
      expect(copy, name).toBeDefined();
      expect(copy?.every(text => text.trim().length >= 6 && !text.includes("\uFFFD")), name).toBe(true);
      expect(copy?.[1], name).toMatch(/[\u3400-\u9fff]/u);
    }
  });
  it("covers the actual left palette slots, including inert planned macros without promising they execute", () => {
    const groups = [...leftToolbarCatalogPartA, ...leftToolbarCatalogPartB];
    for (const group of groups) for (const item of group.items) {
      const name = item.macro ?? item.command!;
      const copy = definitions(name);
      expect(copy, `${group.id}/${item.id}: ${name}`).toBeDefined();
      expect(copy?.[0], name).toBeTruthy();
      expect(copy?.[1], name).toMatch(/[\u3400-\u9fff]/u);
    }
  });
  it("covers every panel icon with distinct purpose and preserves variant meanings", () => {
    for (const [id] of [...RHINO_RIGHT_PANELS, ...TOMO_RIGHT_EXTENSIONS]) {
      expect(toolIconHelp(id)?.[0], id).toBeTruthy();
      expect(toolIconHelp(id)?.[1], id).toMatch(/[\u3400-\u9fff]/u);
    }
    expect(toolIconHelp("Circle _Diameter")).not.toEqual(toolIconHelp("Circle _3Point"));
    expect(toolIconHelp("Line _Tangent")).not.toEqual(toolIconHelp("Line _Perpendicular"));
  });
});