import { describe,it,expect } from "vitest";
import { createSubDBoxCage } from "./subd";
import { classifySubDEdges, selectSubDEdges } from "./subdEdgeTypes";

function fixture(){
  const c=createSubDBoxCage();
  c.faces.pop();
  c.creases=[[0,1],[1,0],[4,5]];
  c.softCreases=[[3,2,4,4],[1,5,0,2]];
  return c;
}
describe("SelSubDEdges",()=>{
  it("partitions real edges once, including reversed tags, 100% soft and a gradient",()=>{
    const c=fixture(), before=JSON.stringify(c);
    const r=classifySubDEdges(["m","m"],new Map([["m",c]]));
    if(!r.ok) throw Error(r.error);
    expect(r.counts).toEqual({Smooth:5,Weighted:2,Crease:1,Boundary:4});
    expect(selectSubDEdges(r,["Weighted","Weighted","Crease"])).toEqual(
      [[0,1],[1,5],[2,3]].map(vertices=>({meshId:"m",controlComponent:{kind:"edge",vertices}})));
    expect(selectSubDEdges(r,["Boundary"]).map(p=>p.controlComponent.vertices))
      .toEqual([[4,5],[4,7],[5,6],[6,7]]);
    expect(JSON.stringify(c)).toBe(before);
    c.faces.reverse(); c.level=4; c.smooth=false;
    expect(classifySubDEdges(["m"],new Map([["m",c]]))).toEqual(r);
  });
  it("doesn't weld coincident cages or invent render diagonals or implicit selections",()=>{
    const c=createSubDBoxCage();
    const cages=new Map([["a",c],["b",c],["unused",c]]);
    const r=classifySubDEdges(["a","b"],cages);
    if(!r.ok) throw Error(r.error);
    expect(r.available).toEqual(["Smooth"]);
    expect(r.counts.Smooth).toBe(24);
    expect(selectSubDEdges(r,[])).toEqual([]);
    expect(selectSubDEdges(r,["Smooth"]).filter(p=>p.meshId==="b")).toHaveLength(12);
    for(const ids of [[],["a","bad"],[""]]) expect(classifySubDEdges(ids,cages).ok).toBe(false);
  });
  it("rejects bad faces, third owners, winding conflicts, bow ties and stale or conflicting tags",()=>{
    for(const patch of [
      {faces:[[0,1,2],[1,0,3],[0,1,4]]},{faces:[[0,1,2],[0,1,3]]},
      {faces:[[0,1,2],[0,3,4]]},{faces:[[0,1,2],[2,1,0]]},
      {faces:[[0,1,3,1]]},{faces:[[0,2,8]]},{faces:[]},
      {creases:[[0,2]]},{creases:[[0,1]],softCreases:[[1,0,1,1]]},
      {softCreases:[[1,0,5,1]]},{softCreases:[[4,5,2,2]],faces:fixture().faces},
    ]){
      const invalid=Object.assign(createSubDBoxCage(),patch);
      expect(classifySubDEdges(["a","b"],new Map([["a",fixture()],["b",invalid]])).ok).toBe(false);
    }
  });
});
