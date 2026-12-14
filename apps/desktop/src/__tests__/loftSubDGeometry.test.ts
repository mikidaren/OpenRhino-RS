import { describe, expect, it } from "vitest";
import { loftCage } from "../rhino/loftSubDGeometry";
import { beginLoftSubD, reduceLoftSubD } from "../rhino/loftSubDWorkflow";
import { subdCageToMesh } from "../core/geometry/subd";
import type { CurveData } from "../types/blueprint";

function ring(id: string, z: number): CurveData {
  return { id, closed:true, kind:"Polyline",
    points:[[0,0],[3,0],[3,3],[0,3],[0,0]].map(([x,y])=>({x,y,z})) };
}
const curves = [ring("b",4),ring("a",0)];
function draft(profiles: CurveData[]) {
  return profiles.reduce((s,c)=>reduceLoftSubD(s,{type:"pick",profile:{id:c.id!,closed:c.closed}}),beginLoftSubD()).draft;
}
describe("interactive LoftSubD cage",()=>{
  it("builds open ends in selection order, honors knot seam and renders the actual cage",()=>{
    const d = draft(curves);
    const cage = loftCage({...d,sections:d.sections.map(s=>({...s,seam:0.25,flipped:true}))}, [...curves].reverse())!;
    expect(cage.vertices).toHaveLength(8);
    expect(cage.vertices.slice(0,2)).toEqual([[3,0,4],[0,0,4]]);
    expect(cage.faces).toHaveLength(4);
    expect(cage.faces[3]).toEqual([3,0,4,7]);
    expect(subdCageToMesh(cage,"preview").indices.length).toBeGreaterThan(24);
    expect(curves[0].points).toHaveLength(5);
  });
  it("uses Closed along the loft, not across open profiles; divisions interpolate",()=>{
    const open = [[0,0],[3,0],[3,3]].map(([x,y],i):CurveData=>({ id:String(i),closed:false,kind:"Polyline",
      points:[0,5].map(z=>({x,y,z})) }));
    const d = draft(open);
    const cage = loftCage({...d,options:{...d.options,closed:true,divisions:2}},open)!;
    expect(cage.faces).toHaveLength(6);
    expect(cage.vertices[2]).toEqual([1.5,0,0]);
    expect(cage.faces[5]).toEqual([10,11,1,0]);
  });
  it("never substitutes dummy geometry, resamples only on request",()=>{
    const d = draft(curves);
    const other = ring("b",4); other.points.splice(1,1);
    const mixed = [other,curves[1]];
    expect(loftCage(d,[])).toBeNull();
    expect(loftCage(d,mixed)).toBeNull();
    expect(loftCage({...d,options:{...d.options,shapeSegments:6}},mixed)?.faces).toHaveLength(6);
    expect(loftCage(d,[ring("a",4),ring("b",4)])).toBeNull();
    expect(loftCage({...d,options:{...d.options,divisions:65,shapeSegments:64}},curves)).toBeNull();
  });
});

it("rejects crossed coplanar site panels before subdivision and recovers after Flip",()=>{
  const profiles:CurveData[]=[
    {id:"a",kind:"Polyline",closed:false,points:[{x:0,y:0,z:7},{x:4,y:0,z:7}]},
    {id:"b",kind:"Polyline",closed:false,points:[{x:3,y:1,z:7},{x:0,y:1,z:7}]},
  ];
  const before=structuredClone(profiles);
  const selected=profiles.reduce((state,c)=>reduceLoftSubD(state,
    {type:"pick",profile:{id:c.id!,closed:false}}),beginLoftSubD());
  const preview=reduceLoftSubD(selected,{type:"enter"});
  const d=preview.draft;
  // This unequal bow tie has nonzero signed area; a zero-area check misses it.
  expect(loftCage(d,profiles)).toBeNull();
  expect(loftCage({...d,options:{...d.options,divisions:3}},profiles)).toBeNull();
  const flipped=reduceLoftSubD(preview,{type:"flip",id:"b"});
  expect(loftCage(flipped.draft,profiles)?.faces).toHaveLength(1);
  expect(profiles).toEqual(before);
  // A projection crossing alone must not reject genuinely skew spatial edges.
  profiles[1].points[0].z=8;
  expect(loftCage(d,profiles)?.faces).toHaveLength(1);
});
