import {describe,it,expect,vi} from "vitest";
import {createPointCurveGhostV2} from "./exactCurveGhostV2";
import type {Pt} from "./types";

const tick=()=>new Promise(r=>setTimeout(r,0));
const points:Pt[]=[[0,0,0],[1,1,1],[3,2,0]];
describe("stateless native curve preview",()=>{
  it("uses native sampled curve and never shows delayed results for a newer pointer", async()=>{
    const a:Pt=[4,2,1], b:Pt=[5,2,2];
    const samples=[{x:0,y:0,z:0},{x:2,y:.1,z:3}];
    const calls: ((s:typeof samples)=>void)[]=[];
    const sampler=vi.fn(()=>new Promise<typeof samples>(r=>calls.push(r)));
    const repaint=vi.fn();
    const ghost=createPointCurveGhostV2(points,"interpolate",3,sampler);
    ghost.hover(a,repaint);
    ghost.hover(b,repaint);
    expect(ghost.preview(b)).toBeUndefined();
    calls[0](samples);
    await tick();
    expect(ghost.preview(b)).toBeUndefined();
    expect(repaint).not.toHaveBeenCalled();
    expect(sampler).toHaveBeenLastCalledWith({points:[...points,b].map(([x,y,z])=>({x,y,z})),mode:"interpolate",degree:3,closed:false});
    calls[1](samples);
    await tick();
    expect(ghost.preview(a)).toBeUndefined();
    expect(ghost.preview(b)).toEqual(samples);
    expect(repaint).toHaveBeenCalledTimes(1);
    ghost.hover(b,repaint);
    expect(sampler).toHaveBeenCalledTimes(2);
  });
  it("clears the old curve when the latest native preview is degenerate",async()=>{
    const sampler=vi.fn().mockResolvedValueOnce([{x:0,y:0,z:0},{x:5,y:6,z:1}]).mockResolvedValueOnce(undefined);
    const ghost=createPointCurveGhostV2(points,"controls",undefined,sampler);
    ghost.hover([4,4,4],()=>{});await tick();
    expect(ghost.preview([4,4,4])).toBeDefined();
    ghost.hover([5,5,5],()=>{});await tick();
    expect(ghost.preview([5,5,5])).toBeUndefined();
    expect(ghost.preview([4,4,4])).toBeUndefined();
  });
});

it("retires an invalid ray without cancelling the draft or replaying a late sample",async()=>{
  const point:Pt=[4,4,3], samples=[{x:0,y:0,z:0},{x:4,y:4,z:3}];
  const requests:((value:typeof samples)=>void)[]=[];
  const sampler=vi.fn(()=>new Promise<typeof samples>(resolve=>requests.push(resolve)));
  const repaint=vi.fn();
  const ghost=createPointCurveGhostV2(points,"controls",undefined,sampler);
  ghost.hover(point,repaint);
  ghost.invalidate();
  requests[0](samples);await tick();
  expect(ghost.preview(point)).toBeUndefined();
  expect(repaint).not.toHaveBeenCalled();
  ghost.hover(point,repaint);
  requests[1](samples);await tick();
  expect(ghost.preview(point)).toEqual(samples);
  expect(repaint).toHaveBeenCalledTimes(1);
});
