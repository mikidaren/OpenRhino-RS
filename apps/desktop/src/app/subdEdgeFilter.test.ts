import { describe,it,expect } from "vitest";
import { createSubDBoxCage } from "../core/geometry/subd";
import { resolveCommandInput } from "../rhino/commands";
import { edgeFilterSnapshot,parseEdgeFlags } from "./subdEdgeFilter";
import { stageNativeSubDEdit } from "./nativeSubDEdit";

describe("SelSubDEdges adapter",()=>{
  it("accepts documented explicit switches only, no implicit all or Tolerance",()=>{
    const r=resolveCommandInput("SelSubDEdges Weighted=Yes crease = yEs SMOOTH=No Boundary=No")!;
    expect(r.spec.options?.map(o=>o.key)).toEqual(["Smooth","Weighted","Crease","Boundary"]);
    expect(parseEdgeFlags(r.rawArgs)).toEqual(["Weighted","Crease"]);
    expect(parseEdgeFlags("")).toBeNull();
    expect(parseEdgeFlags("Weighted=No")).toEqual([]);
    for(const raw of ["Tolerance=2","Crease=true","Naked=Yes","Smooth","Weighted=Yes Weighted=No"])
      expect(()=>parseEdgeFlags(raw)).toThrow();
  });
  it("turns only authored matches into selectable paths and rejects stale cages",async()=>{
    const c=createSubDBoxCage();c.softCreases=[[0,1,4,4]];c.creases=[[1,2]];
    const cages=new Map([["x",c]]), s=edgeFilterSnapshot(cages);
    expect(s.matches(id=>cages.get(id))).toBe(true);
    expect(s.matches(()=>({...c}))).toBe(false);
    expect(s.matches(()=>undefined)).toBe(false);
    const picks=s.picks(["Weighted"]);
    expect(picks).toHaveLength(1);
    expect(picks[0]!.controlComponent).toEqual({kind:"edge",vertices:[0,1]});
    expect(picks[0]!.triangleIndices).toHaveLength(0);
    expect(picks[0]!.controlPath!.length).toBeGreaterThan(1);
    const r=await stageNativeSubDEdit("RemoveCrease",{},picks,cages);
    if (!r.ok) throw Error(r.message);
    expect(r.changed).toBe(1);
    expect(r.nextCages.get("x")!.softCreases??[]).toEqual([]);
    expect(r.nextCages.get("x")!.creases).toEqual([[1,2]]);
    expect(c.softCreases).toEqual([[0,1,4,4]]);
  });
});
