import {describe,it,expect,vi} from "vitest";
import {createPointCurveGhostV2,sampleControlPointCurveV2,sampleInterpCurveV2} from "./exactCurveGhostV2";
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
    const ghost=createPointCurveGhostV2(points,"interpolate",3,{sampler});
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
    const ghost=createPointCurveGhostV2(points,"controls",undefined,{sampler});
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
  const ghost=createPointCurveGhostV2(points,"controls",undefined,{sampler});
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

describe("synchronous curve preview fallback",()=>{
  it("evaluates clamped uniform B-spline matching control endpoints immediately without WASM",()=>{
    const sampled=sampleControlPointCurveV2([[0,0,0],[1,2,0],[3,2,0],[4,0,0]]);
    expect(sampled).toHaveLength(65);
    expect(sampled![0]).toEqual({x:0,y:0,z:0});
    expect(sampled![64]).toEqual({x:4,y:0,z:0});
    expect(sampled![32].y).toBeGreaterThan(0.5);
  });
  it("evaluates smooth centripetal Catmull-Rom curve through interpolation points",()=>{
    const sampled=sampleInterpCurveV2([[0,0,0],[1,1,0],[2,0,0]]);
    expect(sampled).toBeDefined();
    expect(sampled!.length).toBeGreaterThanOrEqual(3);
    expect(sampled![0]).toEqual({x:0,y:0,z:0});
    expect(sampled![sampled!.length-1]).toEqual({x:2,y:0,z:0});
  });
  it("returns synchronous preview immediately on default sampler before WASM resolves",()=>{
    const ghost=createPointCurveGhostV2(points,"controls");
    const immediate=ghost.preview([4,2,1]);
    expect(immediate).toHaveLength(65);
    expect(immediate![0]).toEqual({x:0,y:0,z:0});
    expect(immediate![64]).toEqual({x:4,y:2,z:1});
  });
});

it("prepares the effective closed degree and discards stale native samples",async()=>{
  const a:Pt=[1,2,3],b:Pt=[3,5,7],c:Pt=[4,1,9];
  type Samples={x:number;y:number;z:number}[];
  const pending:((samples:Samples)=>void)[]=[];
  const sampler=vi.fn(()=>new Promise<Samples>(resolve=>pending.push(resolve)));
  const ghost=createPointCurveGhostV2([a,b],"controls",4,{sampler,closed:true});
  const repaint=vi.fn();
  ghost.hover(a,repaint);
  expect(sampler).toHaveBeenLastCalledWith({mode:"controls",closed:true,degree:1,
    points:[{x:1,y:2,z:3},{x:3,y:5,z:7}]});
  ghost.hover(c,repaint);
  expect(sampler).toHaveBeenLastCalledWith({mode:"controls",closed:true,degree:2,
    points:[{x:1,y:2,z:3},{x:3,y:5,z:7},{x:4,y:1,z:9}]});
  pending[0](sampleControlPointCurveV2([a,b],1,65,true)!);await tick();
  expect(repaint).not.toHaveBeenCalled();
  const now=sampleControlPointCurveV2([a,b,c],2,65,true)!;
  expect(now[0]).toEqual({x:2,y:3.5,z:5});expect(now[64]).toEqual(now[0]);
  pending[1](now);await tick();
  expect(ghost.preview(c)).toEqual(now);
  expect(repaint).toHaveBeenCalledTimes(1);
  ghost.invalidate();
  expect(ghost.preview(c)).toBeUndefined();
});


it("keeps native closed interpolation of the accepted path separate from a prospective point",async()=>{
  const end:Pt=[4,1,3], next:Pt=[1,5,4];
  const accepted=[...points,end];
  const base=[{x:0,y:0,z:0},{x:4,y:1,z:3},{x:0,y:0,z:0}];
  const extended=[{x:0,y:0,z:0},{x:1,y:5,z:4},{x:0,y:0,z:0}];
  const sampler=vi.fn().mockResolvedValueOnce(base).mockResolvedValueOnce(extended);
  const repaint=vi.fn(), ghost=createPointCurveGhostV2(accepted,"interpolate",3,{closed:true,sampler});
  const short=createPointCurveGhostV2(points,"interpolate",3,{closed:true,sampler});
  short.prepareAccepted(repaint,()=>true);
  expect(sampler).not.toHaveBeenCalled();
  ghost.prepareAccepted(repaint,()=>true);
  ghost.hover(end,repaint); // Stationary cursor needs no second native fit.
  expect(sampler).toHaveBeenCalledTimes(1);
  expect(sampler).toHaveBeenCalledWith({points:accepted.map(([x,y,z])=>({x,y,z})),mode:"interpolate",degree:3,closed:true});
  await tick();
  expect(ghost.acceptedPreview()).toEqual(base);
  ghost.hover(next,repaint);
  expect(ghost.preview(next)).toEqual(base); // Keep the accepted loop while fitting the next one.
  await tick();
  expect(ghost.preview(next)).toEqual(extended);
  ghost.invalidate();
  expect(ghost.preview(next)).toEqual(base);
  expect(ghost.acceptedPreview()).toEqual(base);
});

it("does not cache or repaint an accepted interpolation of a retired draft",async()=>{
  const accepted:Pt[]=[...points,[4,1,3]];
  const sampler=vi.fn(async()=>[{x:0,y:0,z:0},{x:4,y:1,z:3},{x:0,y:0,z:0}]);
  const repaint=vi.fn(), ghost=createPointCurveGhostV2(accepted,"interpolate",3,{closed:true,sampler});
  let live=true;
  ghost.prepareAccepted(repaint,()=>live);
  live=false;
  await tick();
  expect(repaint).not.toHaveBeenCalled();
  expect(ghost.acceptedPreview()).toBeUndefined();
});

it("previews accepted and prospective optioned open interpolation only from the same native request",async()=>{
  const end=points[points.length-1], next:Pt=[4,1,3];
  const base=[{x:0,y:0,z:0},{x:3,y:2,z:0}], extended=[base[0],{x:4,y:1,z:3}];
  const interpolation={knotStyle:"sqrt_chord",startTangent:{type:"chord"},
    endTangent:{type:"direction",vector:{x:0,y:1,z:2}}} as const;
  const sampler=vi.fn().mockResolvedValueOnce(base).mockResolvedValueOnce(extended);
  const ghost=createPointCurveGhostV2(points,"interpolate",3,{interpolation,sampler});
  const defaultSampler=createPointCurveGhostV2(points,"interpolate",3,{interpolation});
  expect(defaultSampler.acceptedPreview()).toBeUndefined();
  expect(defaultSampler.preview(next)).toBeUndefined(); // no Catmull-Rom lookalike
  const repaint=vi.fn();
  ghost.prepareAccepted(repaint,()=>true);
  ghost.hover(end,repaint);
  expect(sampler).toHaveBeenCalledTimes(1);
  expect(sampler).toHaveBeenLastCalledWith({points:points.map(([x,y,z])=>({x,y,z})),
    mode:"interpolate",degree:3,closed:false,...interpolation});
  await tick();
  expect(ghost.acceptedPreview()).toEqual(base);
  ghost.hover(next,repaint);
  expect(ghost.preview(next)).toEqual(base);
  expect(sampler).toHaveBeenLastCalledWith({points:[...points,next].map(([x,y,z])=>({x,y,z})),
    mode:"interpolate",degree:3,closed:false,...interpolation});
  await tick();
  expect(ghost.preview(next)).toEqual(extended);
  expect(ghost.acceptedPreview()).toEqual(base);
});
