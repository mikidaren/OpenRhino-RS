import { describe,expect,it } from "vitest";
import { createSubDBoxCage } from "./subd";
import { selectSubDFacesToBoundary as fill, subdFaceBoundaries as outline } from "./subdFaceRegions";

const grid = {vertices:Array.from({length:16},(_,i):[number,number,number]=>[i%4,Math.floor(i/4),i%3]),
  faces:[0,1,2,4,5,6,8,9,10].map(i=>[i,i+1,i+5,i+4])};
const cages = new Map([["a",grid],["b",grid]]);
const face = (index:number,meshId="a")=>({meshId,controlComponent:{kind:"face" as const,index}});
const pick = (...ids:number[])=>ids.map(i=>face(i));

describe("SelFacesToBoundary: click into regions between selected faces and naked borders",()=>{
  it("retains diagonal barriers and fills only the clicked four-connected region",()=>{
    const base=pick(7,3,1,5);
    const r=fill(cages,base,face(4));
    expect(r).toEqual({ok:true,selection:[...base,face(4)],added:[face(4)]});
    if(!r.ok) throw Error(r.error);
    expect(fill(cages,r.selection,face(0))).toMatchObject({selection:[...base,face(4),face(0)]});
    expect(base).toEqual(pick(7,3,1,5));
  });
  it("uses a naked border, preserves other cages and adds only new IDs once",()=>{
    const base=[face(0,"b"),...pick(1,4,7,1)];
    expect(fill(cages,base,face(6))).toEqual({ok:true,selection:[face(0,"b"),...pick(1,4,7,0,3,6)],added:pick(0,3,6)});
    expect(fill(cages,base,face(4))).toMatchObject({ok:true,added:[]});
    expect(fill(cages,[],face(4))).toMatchObject({added:pick(0,1,2,3,4,5,6,7,8)});
  });
  it("does not select an unbounded closed shell or jump disconnected components",()=>{
    const box=new Map([["a",createSubDBoxCage()]]);
    expect(fill(box,[],face(1)).ok).toBe(false);
    expect(fill(box,pick(0),face(1))).toMatchObject({added:pick(1,2,3,4,5)});
    const two=new Map([["a",{...grid,faces:[grid.faces[0]!,grid.faces[8]!]}]]);
    expect(fill(two,[],face(1))).toMatchObject({added:pick(1)});
  });
  it("rejects stale, non-face and display-only picks even on another parent",()=>{
    for(const bad of [face(9),face(1.1),face(-1,"b"),face(1,"gone"),{meshId:"a",triangleIndices:[0]},
      {meshId:"a",controlComponent:{kind:"vertex" as const,index:1}}]) {
      expect(fill(cages,[face(0),bad],face(1)).ok).toBe(false);
      expect(outline(cages,[face(0),bad]).ok).toBe(false);
      expect(fill(cages,[],bad).ok).toBe(false);
    }
  });
  it("rejects non-manifold edges, bow ties, repeated IDs, invalid indices and duplicate faces",()=>{
    for(const faces of [[[0,1,2],[1,0,3],[0,1,4]],[[0,1,2],[0,3,4]],[[0,1,1]],[[0,1,16]],[[0,1,2],[2,1,0]]]){
      const malformed=new Map([["a",{...grid,faces}]]);
      expect(fill(malformed,[],face(0)).ok).toBe(false);
      expect(outline(malformed,pick(0)).ok).toBe(false);
    }
  });
});

describe("oriented control boundaries (not the face selection command)",()=>{
  it("traces exterior and oppositely wound hole, independent of pick order",()=>{
    const ring=pick(0,1,2,3,5,6,7,8);
    const r=outline(cages,ring);
    expect(r).toEqual({ok:true,boundaries:[{meshId:"a",loops:[[0,1,2,3,7,11,15,14,13,12,8,4],[5,9,10,6]]}]});
    expect(outline(cages,ring.reverse())).toEqual(r);
  });
  it("keeps touching outlines separate and avoids crossing parents",()=>{
    expect(outline(cages,[face(0,"b"),face(4),face(0)])).toEqual({ok:true,boundaries:[
      {meshId:"a",loops:[[0,1,5,4],[5,6,10,9]]},{meshId:"b",loops:[[0,1,5,4]]},
    ]});
  });
  it("distinguishes full closed shells from empty selection",()=>{
    expect(outline(new Map([["a",createSubDBoxCage()]]),pick(0,1,2,3,4,5))).toMatchObject({boundaries:[{meshId:"a",loops:[]}]});
    expect(outline(cages,[]).ok).toBe(false);
  });
});

it("traces a pinched corner reproducibly, and rejects inconsistent winding",()=>{
  const region=pick(1,2,3,5,6,7,8);
  const a=outline(cages,region);
  expect(a.ok).toBe(true);
  expect(outline(cages,region.reverse())).toEqual(a);
  const flipped=new Map([["a",{...grid,faces:[[0,1,5,4],[1,5,6,2]]}]]);
  expect(outline(flipped,pick(0,1)).ok).toBe(false);
});
