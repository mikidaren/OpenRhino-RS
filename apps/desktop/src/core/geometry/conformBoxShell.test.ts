import { it, expect } from "vitest";
import { meshCsg } from "./meshCsg";
import { makeBox } from "./meshBuilders";
import { computeMeshStats } from "./localOps";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { conformBoxShell } from "./conformBoxShell";

const box=(x:number)=>{const m=makeBox(2,3,4,{x,y:0,z:0});return {...m,indices:m.positions.map((_,i)=>i)};};
const cut=()=>meshCsg("Difference",box(0),box(1));
it("resolves four exact T junctions without changing positions",()=>{
  const raw=cut(), original=JSON.stringify(raw);
  expect(hasClosedTriangleShell(raw)).toBe(false);
  const result=conformBoxShell(raw)!;
  expect(result).not.toBeNull();
  expect(result.positions).toEqual(raw.positions);
  expect(result.indices.length).toBe(raw.indices.length+12);
  expect(JSON.stringify(raw)).toBe(original);
  expect(hasClosedTriangleShell(result)).toBe(true);
  expect(Math.abs(computeMeshStats(result).volume)).toBeCloseTo(12,10);
  expect(conformBoxShell(result)).toBeNull();
});
it("does not guess through a crack, deleted, reversed or duplicate face",()=>{
  const raw=cut();
  for(const delta of [1/1024,1e-12]){
    const crack=cut();
    const mid=crack.positions.find(v=>v[0]===0 && v[1]===0)!;
    mid[0]-=delta;
    expect(conformBoxShell(crack)).toBeNull();
  }
  const t=raw.indices;
  for(const indices of [t.slice(3),[...t,...t.slice(0,3)],[...t.slice(0,3).reverse(),...t.slice(3)]]){
    expect(conformBoxShell({...raw,indices})).toBeNull();
  }
});
it("preserves surface area and leaves non-axis shells alone",()=>{
  const raw=cut();
  expect(computeMeshStats(raw).area).toBeCloseTo(38,10);
  expect(computeMeshStats(conformBoxShell(raw)!).area).toBeCloseTo(38,10);
  for (const p of raw.positions) p[0]+=p[1];
  expect(conformBoxShell(raw)).toBeNull();
  expect(hasClosedTriangleShell(raw)).toBe(false);
});
