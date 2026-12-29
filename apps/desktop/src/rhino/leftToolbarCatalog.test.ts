import { describe, expect, it } from "vitest";
import { leftToolbarCatalogPartA } from "./leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "./leftToolbarCatalogPartB";
import { leftToolbarCommand } from "./leftToolbarDispatch";

const groups = [...leftToolbarCatalogPartA, ...leftToolbarCatalogPartB];

describe("integrated Rhino left catalog", () => {
  it("preserves all 268 one-based positions and their native column counts", () => {
    expect(groups.map(group => group.columns)).toEqual([5, 5, 5, 4, 4, 3, 4, 8, 5, 6, 8, 5, 7, 6]);
    expect(groups.map(group => group.items.length)).toEqual([17, 17, 10, 7, 7, 5, 7, 43, 14, 26, 44, 17, 33, 21]);
    const entries = groups.flatMap(group => group.items);
    expect(new Set(entries.map(item => item.id)).size).toBe(268);
    for (const group of groups) {
      expect(group.primary === null || group.items.some(item => item.id === group.primary)).toBe(true);
      expect(new Set(group.items.map(item => item.row + ":" + item.col)).size).toBe(group.items.length);
      for (const item of group.items) {
        expect(item.row).toBeGreaterThanOrEqual(1);
        expect(item.col).toBeGreaterThanOrEqual(1);
        expect(item.col).toBeLessThanOrEqual(group.columns);
        expect(item.labelZh).toBeTruthy();
      }
    }
  });

  it("retains the documented nested target but executes no inert source macro", () => {
    const entries = groups.flatMap(group => group.items);
    expect(entries.filter(item => item.nestedGroupId).map(item => [item.id, item.nestedGroupId]))
      .toEqual([["curve-tools-2-1", "points-edit"]]);
    expect(groups[0].primary).toBe("lines-1-2");
    expect(leftToolbarCommand(groups[0].items[0])).toBe("Line");
    const activeVariants:Record<string,string>={
      "subd-creation-2-6":"SubDRevolve","subd-creation-3-4":"ExtractSrf _SubD",
      "circle-1-2":"CircleDiameter","circle-1-3":"Circle3Pt","arc-1-2":"Arc _StartPoint",
      "surface-creation-2-2":"Plane3Point","surface-creation-2-3":"PlaneVertical",
      "solid-creation-1-4":"Sphere _Diameter","solid-creation-3-5":"ExtrudeCrvSolid",
      "rectangle-1-2":"Rectangle _Center","rectangle-1-3":"Rectangle _3Point",
      "arc-1-3":"Arc _StartPoint _EndDirection",
      "arc-1-4":"Arc _StartPoint _Radius",
      "rectangle-2-1":"Rectangle _Vertical",
      "polygon-1-2":"Polygon _Circumscribed",
      "polygon-1-3":"Polygon _Edge",
      "polygon-1-4":"Polygon _NumSides=4",
      "polygon-2-1":"Polygon _NumSides=4 _Circumscribed",
      "polygon-2-2":"Polygon _NumSides=4 _Edge",
      "ellipse-1-2":"Ellipse _Diameter",
      "ellipse-1-3":"Ellipse _FromFoci",
      "ellipse-2-1":"Ellipse _Corner",
      "curves-3-5":"Helix","curves-4-1":"Spiral","ellipse-1-1":"Ellipse",
      "lines-1-3":"LineBothSides","lines-1-5":"LineVertical","lines-2-1":"LineFourPoint",
      "lines-2-2":"LineBisector","lines-2-3":"LineAngled","lines-2-4":"LineThroughPt",
      "curves-1-5":"HandleCurve","curves-2-1":"CurveThroughPt","curves-2-4":"Conic",
      "curves-2-5":"Conic _Tangent","curves-3-1":"Parabola","curves-3-2":"Parabola _Focus",
      "curves-3-3":"Hyperbola","curves-3-4":"Catenary",
      "circle-2-2":"Circle _Vertical","circle-2-3":"Circle _Vertical _Diameter",
      "circle-2-4":"Circle _Deformable","circle-2-5":"Circle _FitPoints",
      "ellipse-2-2":"Ellipse _Deformable","ellipse-2-3":"Ellipse _FitPoints",
      "rectangle-2-2":"Rectangle _Rounded","polygon-2-3":"Polygon _Star",
      "solid-tools-3-4":"MoveFace _ToBoundary","surface-tools-3-2":"Rebuild _Surface",
      "surface-tools-3-5":"ChangeDegree _Surface","surface-tools-5-7":"Zebra",
      "curve-tools-5-6":"Project",
      "solid-creation-3-3":"Pipe _Cap=Flat","solid-creation-3-4":"Pipe _Cap=Round",
    };
    expect(Object.entries(activeVariants).map(([id])=>leftToolbarCommand(entries.find(item=>item.id===id)!)))
      .toEqual(Object.values(activeVariants));
    for (const source of ["Line _Normal", "Line _Tangent"]) {
      const item=entries.find(entry=>entry.macro===source);
      expect(item).toBeDefined();
      expect(leftToolbarCommand(item!)).toBeNull();
    }
    const diameter=entries.find(item=>item.id==="solid-creation-1-4")!;
    expect(leftToolbarCommand({...diameter,id:"solid-creation-1-3"})).toBeNull();
    expect(leftToolbarCommand({...diameter,macro:"Sphere _Radius"})).toBeNull();
    expect(leftToolbarCommand({...diameter,macro:"Sphere _Diameter; Delete"})).toBeNull();
    expect(leftToolbarCommand(entries.find(item=>item.id==="solid-creation-1-3")!)).toBe("Sphere");
    expect(leftToolbarCommand(entries.find(item=>item.id==="surface-tools-4-2")!)).toBe("Split");
    expect(leftToolbarCommand(entries.find(item=>item.id==="curve-tools-3-3")!)).toBe("Rebuild");
    expect(leftToolbarCommand(entries.find(item=>item.id==="surface-tools-3-2")!)).toBe("Rebuild _Surface");
    const spoof=entries.find(item=>item.id==="arc-1-2")!;
    expect(leftToolbarCommand({...spoof,macro:"Arc _Center"})).toBeNull();
    for (const item of entries.filter(item => !activeVariants[item.id]&&/\s/.test(item.macro?.trim() ?? ""))) {
      expect(leftToolbarCommand(item)).toBeNull();
    }
  });
});
