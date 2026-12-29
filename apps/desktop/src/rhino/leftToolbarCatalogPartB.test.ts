import { describe, expect, it } from "vitest";
import { findCommandSpec } from "./commands";
import { leftToolbarCommand } from "./leftToolbarDispatch";
import { leftToolbarCatalogPartB as groups } from "./leftToolbarCatalogPartB";

const items = groups.flatMap(group => group.items);
const reviewed:Readonly<Record<string,string>>={
  "subd-creation-2-6":"SubDRevolve","subd-creation-3-4":"ExtractSrf _SubD",
  "solid-creation-1-4":"Sphere _Diameter","surface-creation-2-2":"Plane3Point","surface-creation-2-3":"PlaneVertical","solid-creation-3-5":"ExtrudeCrvSolid",
  "solid-tools-3-4":"MoveFace _ToBoundary","surface-tools-3-2":"Rebuild _Surface",
  "surface-tools-3-5":"ChangeDegree _Surface","surface-tools-5-7":"Zebra","curve-tools-5-6":"Project",
  "solid-creation-3-3":"Pipe _Cap=Flat","solid-creation-3-4":"Pipe _Cap=Round",
};

describe("Rhino 9 catalog B.8–B.14", () => {
  it("keeps all 198 slots, original grids and primary identities", () => {
    expect(groups.map(group => group.items.length)).toEqual([43, 14, 26, 44, 17, 33, 21]);
    expect(groups.map(group => group.columns)).toEqual([8, 5, 6, 8, 5, 7, 6]);
    expect(items).toHaveLength(198);
    expect(new Set(items.map(item => item.id)).size).toBe(198);
    expect(groups.map(group => group.items.find(item => item.id === group.primary)?.command))
      .toEqual(["Fillet", "PointsOn", "Plane", "FilletSrf", "Box", "BooleanUnion", "SubDBox"]);
    for (const group of groups) {
      expect(new Set(group.items.map(({ row, col }) => row + ":" + col)).size).toBe(group.items.length);
      for (const item of group.items) {
        expect(item.row).toBeGreaterThan(0);
        expect(item.col).toBeGreaterThan(0);
        expect(item.col).toBeLessThanOrEqual(group.columns);
        expect(item.labelZh).toBeTruthy();
      }
    }
  });

  it("retains documentary macros and invokes only the reviewed dedicated variants", () => {
    const at = (id: string) => items.find(item => item.id === id);
    expect(at("surface-creation-2-2")).toMatchObject({ labelZh: "三点平面", macro: "Plane _3Point", availability: true });
    expect(at("solid-creation-3-4")).toMatchObject({ macro: "Pipe (_Cap=_Round)", availability: true });
    expect(at("solid-creation-3-5")).toMatchObject({ macro: "ExtrudeCrv _Solid=Yes", availability: true });
    expect(at("solid-tools-3-4")).toMatchObject({ macro: "MoveFace _ToBoundary", availability: true });
    expect(at("surface-tools-5-7")).toMatchObject({ macro: "Zebra / EMap / CurvatureAnalysis", nested: false, availability: true });
    expect(at("subd-creation-2-6")).toMatchObject({ macro: "Revolve (SubD)", availability: true });
    expect(at("curve-tools-2-1")).toMatchObject({ nested: true, nestedGroupId: "points-edit" });
    expect(at("curve-tools-5-6")).toMatchObject({tier:"P1",availability:true});
    expect(at("subd-creation-4-2")).toMatchObject({tier:"P2",availability:null});
    expect(at("subd-creation-4-3")).toMatchObject({tier:"P2",availability:null});
    for (const item of items.filter(item => item.macro)) {
      expect(item.command).toBeUndefined();
      expect(item.availability).toBe(Boolean(reviewed[item.id]));
      expect(leftToolbarCommand(item)).toBe(reviewed[item.id]??null);
    }
  });

  it("does not launch snippets, aliases or unregistered commands from enabled slots", () => {
    const enabled = items.filter(item => item.availability === true);
    expect(enabled.length).toBeGreaterThan(0);
    for (const item of enabled) {
      if(reviewed[item.id]){expect(leftToolbarCommand(item)).toBe(reviewed[item.id]);continue;}
      expect(item.command).toMatch(/^[A-Za-z0-9]+$/);
      expect(findCommandSpec(item.command!)?.name).toBe(item.command);
      expect(item.macro).toBeUndefined();
      expect(item.tier).not.toBe("P2");
    }
  });

  it("enables Plane and MoveEdge while greying out the unimplemented slots", () => {
    const at = (id: string) => items.find(item => item.id === id)!;
    expect(at("surface-creation-2-1")).toMatchObject({ availability: true });
    expect(leftToolbarCommand(at("surface-creation-2-1"))).toBe("Plane");
    expect(at("solid-tools-3-6")).toMatchObject({ availability: true });
    expect(leftToolbarCommand(at("solid-tools-3-6"))).toBe("MoveEdge");
    expect(at("surface-creation-1-1")).toMatchObject({ availability: true });
    expect(leftToolbarCommand(at("surface-creation-1-1"))).toBe("SrfPt");
    expect(leftToolbarCommand(at("surface-creation-1-2"))).toBe("PlanarSrf");
    expect(leftToolbarCommand(at("surface-creation-1-4"))).toBe("Loft");
    const greyed = [
      "subd-creation-1-5", "subd-creation-1-6", "subd-creation-2-5",
    ];
    expect(greyed).toHaveLength(3);
    for(const id of ["1-2","1-3","1-4","2-2","2-6","3-1","3-2","3-3","3-4"])expect(leftToolbarCommand(at("subd-creation-"+id))).not.toBeNull();
    for(const id of ["curve-tools-2-1","points-edit-1-1","surface-tools-1-6"])expect(leftToolbarCommand(at(id))).toBe("PointsOn");
    for (const id of greyed) {
      expect(at(id)?.availability).toBeNull();
      expect(leftToolbarCommand(at(id)!)).toBeNull();
    }
    expect(at("curve-tools-2-1")).toMatchObject({ nested: true, nestedGroupId: "points-edit" });
  });
});
