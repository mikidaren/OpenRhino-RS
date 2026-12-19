import { describe, expect, it } from "vitest";
import { dotPt, lengthPt, type Pt } from "../core/geometry/math";
import { smoothSectionLoft } from "../core/geometry/smoothSectionLoft";
import { persistedCurveGraph } from "./fixtures/curveBlueprintContracts";

function rings(count = 72) {
  return [7,13,8,12].map((r,i) => Array.from({length:count}, (_,j): Pt => {
    const a = j*2*Math.PI/count;
    return [r*Math.cos(a)+i*0.5,r*Math.sin(a),[0,12,32,55][i]];
  }));
}

describe("Blueprint #1: four closed profiles", () => {
  it("keeps the independently testable indexed non-linear display loft", () => {
    const rows = rings();
    const surface = smoothSectionLoft(rows);
    const mesh = surface.mesh(2,8);
    expect(mesh.positions).toHaveLength(144*25);
    expect(new Set(mesh.positions.map(p=>p.join(","))).size).toEqual(mesh.positions.length);
    expect(mesh.indices).toHaveLength(144*24*6);
    expect(mesh.positions[8*144]).toEqual(rows[1][0]);
    expect(mesh.positions[4*144][0]).not.toBeCloseTo((rows[0][0][0]+rows[1][0][0])/2,3);

  });
  it("shares UV points and analytic normals across seam and height spans at both resolutions",()=>{
    const s=smoothSectionLoft(rings());
    for (const [u,v] of [[0,1/3],[0.25,2/3],[0.5,1/3]]) {
      const q=s.at(u,v);
      expect(lengthPt(q.normal)).toBeCloseTo(1,12);
      for(const d of [-1e-8,1e-8]){
        expect(dotPt(q.normal,s.at(u+d,v+d).normal)).toBeGreaterThan(1-1e-10);
      }
      for(const res of [1,2]) {
        const mesh=s.mesh(res,4*res);
        expect(mesh.positions[Math.round(v*12*res)*72*res+u*72*res]).toEqual(q.point);
      }
    }
  });
  it("preserves explicit corners instead of globally merging coincident vertices",()=>{
    const s=smoothSectionLoft(rings(4),[0,1,2,3]);
    const m=s.mesh(1,1);
    expect(m.positions).toHaveLength(32);
    expect(m.positions[0]).toEqual(m.positions[4]);
    expect(dotPt(s.at(-1e-8,0).normal,s.at(1e-8,0).normal)).toBeLessThan(0.5);
  });
  it("rejects misaligned, collapsed, or excessive requests",()=>{
    const rows=rings();
    expect(()=>smoothSectionLoft([rows[0],rows[1].slice(1)])).toThrow();
    expect(()=>smoothSectionLoft([rows[0],rows[0]]).mesh(1,1)).toThrow();
    expect(()=>smoothSectionLoft(rows).mesh(99,99)).toThrow();
  });
});

describe("Stand-alone Hermite mesh helper (not a Rust Blueprint output)",()=>{
  it("retains the original four closed graph sections and Smooth opt-in",()=>{
    const graph=persistedCurveGraph("smoothLoft"),p=graph.nodes[0].params;
    expect(graph.wires[0]).toMatchObject({from_node:"source",from_pin:"geometry",to_node:"vp"});
    expect(p.smooth).toEqual({kind:"Bool",value:true});
    expect(p.cap).toEqual({kind:"Bool",value:true});
    for(const key of ["a","b","c","d"])expect(p[key]).toMatchObject({kind:"Curve",value:{closed:true}});
  });
  it("rebuilds the same four rings as a capped, edge-paired mesh with hard rims",()=>{
    const rows=rings();
    const m=smoothSectionLoft(rows).mesh(2,8,true);
    expect(m.positions).toHaveLength(3600+2*145);
    expect(m.normals).toHaveLength(m.positions.length);
    expect(m.normals[3600][2]).toBeCloseTo(-1);
    expect(Math.abs(dotPt(m.normals[0],m.normals[3600]))).toBeLessThan(0.9);
    const edges=new Map<string,number[]>();
    for(let i=0;i<m.indices.length;i+=3){
      for(let j=0;j<3;j++){
        const a=m.positions[m.indices[i+j]].join(","), b=m.positions[m.indices[i+(j+1)%3]].join(",");
        const key=a<b ? a+"|"+b : b+"|"+a;
        const entry=edges.get(key)??[];
        entry.push(a<b ? 1 : -1);
        edges.set(key,entry);
      }
    }
    expect([...edges.values()].every(v=>v.length===2 && v[0]+v[1]===0)).toBe(true);
    rows[1][0][0]+=1;
    const updated=smoothSectionLoft(rows).mesh(2,4,false);
    expect(updated.positions).toHaveLength(144*13);
    expect(updated.positions[144*4]).toEqual(rows[1][0]);
    expect(updated.positions[144*4][0]-m.positions[144*8][0]).toBe(1);
  });
  it("exposes intentional crease columns and rejects misaligned profiles without a ruled fallback",()=>{
    const rows=rings(4);
    const markedColumns="0,1, 2，3".split(/[,，]/).map(Number);
    const m=smoothSectionLoft(rows,markedColumns).mesh(2,8,false);
    expect(m.positions[8]).toEqual(m.positions[0]);
    expect(dotPt(m.normals[8],m.normals[0])).toBeLessThan(0.5);
    rows[1].pop();
    expect(()=>smoothSectionLoft(rows,markedColumns)).toThrow(/aligned/);
  });
});
