import { describe,expect,it,vi } from "vitest";
import { matchNext,matchPick } from "../rhino/useMatchSubD";
import { matchSubDEdges } from "../core/geometry/matchSubDEdges";
import { createSubDPlaneCage, subdCageToMesh } from "../core/geometry/subd";
import type { SubObjectSelection } from "../types/blueprint";

const pick=(id:string,a:number,b:number):SubObjectSelection=>({
  meshId:id,kind:"edge",controlComponent:{kind:"edge",vertices:[a,b]},
  triangleIndices:[],vertexIndices:[],normal:[0,0,1],centroid:[0,0,0],area:0,
});
function session() {
  const cages=new Map([["A",createSubDPlaneCage(4,2,2,1)],["B",createSubDPlaneCage(4,2,2,1,[0,3,0])]]);
  const j:Parameters<typeof matchNext>[0]={
    api:{resolve:id=>cages.get(id),match:matchSubDEdges,render:subdCageToMesh,commit:vi.fn()},
    options:{direction:"auto"}, phase:"source",
  };
  return {cages,j};
}
describe("MatchSubD two-object picks",()=>{
  it("rejects diagonals, interior edges, duplicate and mixed source picks",()=>{
    const {j}=session();
    expect(matchPick(j,pick("A",1,4)).error).toBeTruthy();
    expect(matchPick(j,pick("A",0,4)).source).toBeUndefined();
    const first=matchPick(j,pick("A",3,4));
    expect(matchPick(first,pick("A",4,3))).toBe(first);
    expect(matchPick(first,pick("B",1,2)).error).toBeTruthy();
    expect(matchPick(first,pick("A",4,3),true).source).toBeUndefined();
    expect(matchPick(first,pick("A",1,2)).error).toBeTruthy();
  });
  it("rejects the same object, previews without mutating either cage, and invalidates stale targets",()=>{
    const {j,cages}=session();
    const before=structuredClone(cages);
    const target=matchNext(matchPick(j,pick("A",3,4)));
    expect(target.phase).toBe("target");
    expect(matchPick(target,pick("A",0,1)).error).toBeTruthy();
    const preview=matchNext(matchPick(target,pick("B",0,1)));
    expect(preview.phase).toBe("preview");
    expect(preview.mesh?.id).toBe("A");
    expect(preview.result?.sample?.maxGap).toBeGreaterThan(0);
    expect(cages).toEqual(before);
    expect(preview.api.commit).not.toHaveBeenCalled();
    cages.delete("B");
    expect(matchNext(preview).mesh).toBeUndefined();
  });
  it("lets users extend a short target chain before confirming",()=>{
    const {j}=session();
    const a=matchPick(matchPick(j,pick("A",3,4)),pick("A",4,5));
    const b=matchNext(matchPick(matchNext(a),pick("B",1,2)));
    expect(b.phase).toBe("target");
    expect(b.error).toBeTruthy();
    const c=matchNext(matchPick(b,pick("B",0,1)));
    expect(c.result?.reversed).toBe(true);
    expect(c.result?.pairs).toEqual([[3,0],[4,1],[5,2]]);
    expect(matchNext(c,{direction:"asPicked"}).result).toBeUndefined();
  });
});
