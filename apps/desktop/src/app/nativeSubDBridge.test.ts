import { describe, expect, it } from "vitest";
import { createSubDPlaneCage, subdCageToMesh } from "../core/geometry/subd";
import { readSoftCreases } from "../core/geometry/subdSoftCrease";
import { stageNativeSubDEdit } from "./nativeSubDEdit";

const edge = (meshId: string, a: number, b: number) => ({
  meshId, controlComponent: { kind: "edge" as const, vertices: [a,b] as [number,number] },
});
const picks = [edge("wall",0,1), edge("roof",1,0), edge("wall",2,1), edge("roof",1,2)];
function fixture() {
  const wall = createSubDPlaneCage(10,10,2,1);
  const roof = createSubDPlaneCage(10,10,2,1,[0,0,3]);
  wall.name = "first";
  roof.softCreases = [[4,1,3,.25]];
  return new Map([["roof",roof],["untouched",createSubDPlaneCage()],["wall",wall]]);
}

describe("Bridge across native cage IDs", () => {
  it("joins in first-pick order, remaps soft endpoints and stages both IDs for one atomic commit", async () => {
    const input = fixture();
    const before = JSON.stringify([...input]);
    const result = await stageNativeSubDEdit("Bridge",{ Join:"Yes", Segments:"1", Crease:"Yes" },picks,input);
    if (!result.ok) throw Error(result.message);
    expect(result.changed).toBe(2);
    expect(result.touched).toEqual(new Set(["wall","roof"]));
    expect(result.nextCages.get("untouched")).toBe(input.get("untouched"));
    expect(result.nextCages.has("roof")).toBe(false);
    const cage = result.nextCages.get("wall")!;
    expect(cage.name).toBe("first");
    expect(cage.faces).toHaveLength(6);
    expect(cage.creases).toHaveLength(4);
    expect(readSoftCreases(cage.softCreases, cage.faces, cage.creases!)).toEqual([[10,7,3,.25]]);
    expect(subdCageToMesh(cage,"wall").positions.flat().every(Number.isFinite)).toBe(true);
    expect(JSON.stringify([...input])).toBe(before);
  });
  it("refuses distinct mesh-level PBR instead of changing the second surface's appearance", async () => {
    const input = fixture();
    const wall = subdCageToMesh(input.get("wall")!, "wall");
    const roof = subdCageToMesh(input.get("roof")!, "roof");
    expect((await stageNativeSubDEdit("Bridge", {}, picks, input, [wall, roof])).ok).toBe(true);
    const before = JSON.stringify([...input]);
    const result = await stageNativeSubDEdit("Bridge", {}, picks, input, [wall, { ...roof, roughness: .2 }]);
    expect(result).toEqual({ok:false, message:"Bridge: the joined cages must have matching object materials and layers."});
    expect(JSON.stringify([...input])).toBe(before);
  });
  it("refuses an unsupported detached bridge, stale inputs or invalid options before changing either object", async () => {
    const input = fixture();
    const before = JSON.stringify([...input]);
    for (const opts of [{Join:"No"}, {Segments:"1x"}, {Straightness:"50"}, {Crease:"maybe"}, {Unknown:"Yes"}] as Record<string,string>[]) {
      const result = await stageNativeSubDEdit("Bridge",opts,picks,input);
      expect(result).toMatchObject({ok:false});
      if ("Join" in opts && !result.ok) expect(result.message).toMatch(/stand-alone/i);
    }
    expect((await stageNativeSubDEdit("Bridge",{},[...picks,edge("untouched",0,1)],input)).ok).toBe(false);
    await expect(stageNativeSubDEdit("Bridge",{},picks.slice(1),input)).rejects.toThrow();
    await expect(stageNativeSubDEdit("Bridge",{},[picks[0],edge("stale",0,1)],input)).rejects.toThrow();
    expect(JSON.stringify([...input])).toBe(before);
  });
});
