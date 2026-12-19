import {expect,it,vi} from "vitest";
// @ts-expect-error -- Vite ?raw import
import dispatcherSource from "./waveLAndR8Commands.ts?raw";
// @ts-expect-error -- Vite ?raw import
import sceneSyncSource from "../../viewport/sceneSync.ts?raw";
import {prepareWaveLAndR8Route} from "../waveLAndR8Route";
import {clippingSectionFrameCorners, type ClippingSectionState} from "../../viewport/clippingSectionFrame";
it("does not download either Rhino 8 module for unrelated commands",()=>{
  const c=vi.fn(async()=>1),e=vi.fn(async()=>2);
  for(const n of ["Move","Hide","Save","Open","Line","Contour","Weld","SubDBox"]) expect(prepareWaveLAndR8Route(n,()=>true,c,e)).toBeUndefined();
  expect(c).not.toHaveBeenCalled();expect(e).not.toHaveBeenCalled();
});
it("matches all existing branches; loads geometry only for engine commands",async()=>{
  const names=[...new Set([...dispatcherSource.matchAll(/\bname === "([^"]+)"/g)].map(m=>m[1]!))];expect(names).toHaveLength(18);
  const engines=[];
  for(const n of names){const c=vi.fn(async()=>1),e=vi.fn(async()=>2);expect((await prepareWaveLAndR8Route(n,()=>true,c,e))?.commands).toBe(1);expect(c).toHaveBeenCalledTimes(1);if(e.mock.calls.length)engines.push(n);}
  expect(engines.sort()).toEqual(["AutoCPlane","ClippingDrawings","ClippingSections","ExtractClippingSections","ExtractClippingSlices","SaveClippingSectionCPlanes","ShrinkWrap","UpdateClippingDrawings"]);
});
it("declines stale work before request and after load",async()=>{
  let live=false,finish!:(v:number)=>void;
  const c=vi.fn(async()=>1),e=vi.fn(()=>new Promise<number>(resolve=>{finish=resolve;}));
  expect(await prepareWaveLAndR8Route("ShrinkWrap",()=>live,c,e)).toBeNull();
  expect(c).not.toHaveBeenCalled();expect(e).not.toHaveBeenCalled();
  live=true;const route=prepareWaveLAndR8Route("ShrinkWrap",()=>live,c,e);
  expect(e).toHaveBeenCalledTimes(1);live=false;finish(2);expect(await route).toBeNull();
});
it("keeps ordered clipping frame on a thin display-only leaf",()=>{
  const s:ClippingSectionState={id:"oblique",name:"Section",origin:{x:3,y:-4,z:20},normal:{x:1,y:0,z:0},xAxis:{x:0,y:1,z:0},yAxis:{x:0,y:0,z:1},enabled:true,visible:true,showDrawing:true,flip:false,cutCurves:[],svg:"",extractedCurveIds:[],meshIds:[],createdAt:0};
  expect(clippingSectionFrameCorners(s,6)).toEqual([{x:3,y:-7,z:17},{x:3,y:-1,z:17},{x:3,y:-1,z:23},{x:3,y:-7,z:23}]);
  for(const invalid of [0,-1,NaN,Infinity])expect(clippingSectionFrameCorners(s,invalid)).toEqual(clippingSectionFrameCorners(s,60));
  expect(sceneSyncSource).toContain('import { clippingSectionFrameCorners } from "./clippingSectionFrame"');
  expect(sceneSyncSource).not.toMatch(/from ["']\.\/rhino8["']/);
});
