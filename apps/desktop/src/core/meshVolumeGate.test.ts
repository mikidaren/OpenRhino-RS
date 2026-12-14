import {expect,it} from "vitest";
import {computeMeshStats} from "./geometry/localOps";
import {makeBox} from "./geometry/meshBuilders";
import {canMeasureVolume,hasClosedTriangleShell} from "./meshVolumeGate";
import {computeQuantityTakeoff,formatTakeoffCsv} from "./takeoffCsv";
import {scheduleVolume} from "../components/scheduleVolume";
import type {TriMeshData} from "../types/blueprint";
const solid=()=>({...makeBox(2,3,4,{x:52,y:25,z:0}),id:"closed"});
function strip(y:number):TriMeshData {
  const points:TriMeshData["positions"]=[[52,y-5,-2],[60,y-5,-2],[60,y+5,2],[52,y+5,2],[68,y-5,-2],[68,y+5,2]];
  return {...solid(),id:"strip"+y,positions:[0,1,2,0,2,3,1,4,5,1,5,2].map(i=>points[i]!),indices:[],normals:[],edges:[]};
}
it("does not count translated sheets as volumes in CSV, properties or schedule",()=>{
  const sheets=[0,20,40].map(strip);
  const only=computeQuantityTakeoff(sheets,{},"m");
  expect(only.totalVolume).toBeNull();
  for (const mesh of sheets) {
    const stats=computeMeshStats(mesh);
    expect(stats.area).toBeCloseTo(172.325273828);
    expect(canMeasureVolume(mesh,stats.volume)).toBe(false);
    expect(scheduleVolume(stats.volume,undefined,mesh)).toBeNull();
  }
  const box=solid();
  expect(scheduleVolume(computeMeshStats(box).volume,undefined,box)).toBe(24);
  const summary=computeQuantityTakeoff([...sheets,box],{},"m");
  expect(summary.rows.map(r=>r.volume)).toEqual([null,null,null,24]);
  expect(formatTakeoffCsv(summary)).toContain("24 (measured only 1/4)");
});
it("exact weld only; rejects gaps, non-finite, collapsed, duplicated and flipped faces",()=>{
  const box=solid();
  expect(hasClosedTriangleShell(box)).toBe(true);
  expect(hasClosedTriangleShell({...box,indices:[]})).toBe(true);
  for(const x of [NaN,Infinity,box.positions[0]![0]+1e-10]){
    const broken=solid(); broken.positions[0]![0]=x;
    expect(hasClosedTriangleShell(broken)).toBe(false);
  }
  const [a,b,c,...rest]=box.indices;
  for(const ids of [[a,a,c,...rest],[a,c,b,...rest],[...box.indices,a,b,c],[...box.indices,c,b,a],
    [a,b,999,...rest],[a,b,0.5,...rest],rest,box.indices.slice(1)]){
    expect(hasClosedTriangleShell({...box,indices:ids as number[]})).toBe(false);
  }
});

it("keeps a 200 mm slab volume consistent in What and takeoff at survey coordinates",()=>{
  const mesh=makeBox(4,3,0.2,{x:512345.67,y:4789123.45,z:120.5});
  expect(Math.abs(computeMeshStats(mesh).volume)).toBeCloseTo(2.4,8);
  expect(computeQuantityTakeoff([mesh],{},"m").totalVolume).toBeCloseTo(2.4,8);
});

it("keeps signed survey stats and gates the open shell in millimetre takeoff", () => {
  const box = makeBox(2, 3, 4, {x: 1e8, y: -2e8, z: 3e8});
  const reversed = {...box, indices: [...box.indices].reverse()};
  const open = {...box, indices: box.indices.slice(3)};
  expect(Math.abs(computeMeshStats(box).volume)).toBe(24);
  expect(computeMeshStats(reversed).volume).toBe(-computeMeshStats(box).volume);
  expect(computeQuantityTakeoff([reversed, open], {}, "mm").rows.map(r => r.volume))
    .toEqual([24e9, null]);
});

it("preserves distinct stats and takeoff fallbacks for incomplete or invalid indices", () => {
  for (const indices of [[0], [0, 1], [0, 1, 99]]) {
    const mesh = {...strip(20), indices};
    expect(computeMeshStats(mesh).triangles).toBe(indices.length < 3 ? 4 : 1);
    expect(computeQuantityTakeoff([mesh], {}, "m").rows[0]).toMatchObject({
      triangles: 0, surfaceArea: 0, volume: null,
    });
  }
});
