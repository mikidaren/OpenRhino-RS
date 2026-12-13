import { expect, it } from "vitest";
import { buildSiteRamp, type LandingEdge } from "../core/geometry/siteRamp";
import type { Pt } from "../core/geometry/math";

// Two synthetic landing strips, 9 m clear run, width 3 m, 450 mm drop,
// 60 mm transverse fall. The two picked boundary edges run opposite ways.
const top: Pt[] = [[0,1.5,2.03],[0,-1.5,1.97],[-2,-1.5,1.97],[-2,1.5,2.03]];
const bottom: Pt[] = [[9,-1.5,1.52],[9,1.5,1.58],[11,1.5,1.58],[11,-1.5,1.52]];
function pick(points: Pt[], edge = 0): LandingEdge {
  return {boundary:{kind:"Polyline",closed:true,points:points.map(([x,y,z])=>({x,y,z}))},edge};
}
it("stitches exactly both landing edges and preserves constant longitudinal and cross grades",()=>{
  const a = pick(top), b = pick(bottom), snapshot = structuredClone([a,b]);
  const { mesh, run, width, rise, slope, crossSlope } = buildSiteRamp(a,b);
  expect([a,b]).toEqual(snapshot);
  expect(run).toBe(9);
  expect(width).toBe(3);
  expect(rise).toBeCloseTo(-0.45);
  expect(slope).toBeCloseTo(-0.05);
  expect(crossSlope).toBeCloseTo(-0.02);
  expect(mesh.edges).toEqual([top[0],top[1],top[1],bottom[0],bottom[0],bottom[1],bottom[1],top[0]]);
  expect(mesh.indices).toHaveLength(6);
  expect(mesh.positions).toHaveLength(6);
  for (const [nx,ny,nz] of mesh.normals) {
    expect(nz).toBeGreaterThan(0);
    expect(-nx/nz).toBeCloseTo(-0.05);
    expect(ny/nz).toBeCloseTo(-0.02);
  }
});
it("handles opposite winding and explicit closing points without renumbering the selected edge",()=>{
  const same = pick([bottom[0],bottom[3],bottom[2],bottom[1],bottom[0]],3);
  expect(buildSiteRamp(pick(top),same)).toEqual(buildSiteRamp(pick(top),pick(bottom)));
  const reverse = buildSiteRamp(same,pick(top));
  expect(reverse.slope).toBeCloseTo(0.05);
  expect(reverse.crossSlope).toBeCloseTo(0.02);
});
it("is invariant under plan rotation and translation, with large survey coordinates",()=>{
  const rotate = (ring:Pt[])=>pick(ring.map(([x,y,z])=>[500000+0.6*x-0.8*y,5100000+0.8*x+0.6*y,z]));
  const result = buildSiteRamp(rotate(top),rotate(bottom));
  expect(result.run).toBeCloseTo(9);
  expect(result.slope).toBeCloseTo(-0.05);
  expect(result.crossSlope).toBeCloseTo(-0.02);
});
it("rejects invalid boundaries, zero length, and conflicting or skew landing edges",()=>{
  const a = pick(top), b = pick(bottom);
  const open = pick(top); open.boundary.closed = false;
  expect(()=>buildSiteRamp(open,b)).toThrow(/closed/);
  expect(()=>buildSiteRamp(pick(top,4),b)).toThrow(/index/);
  expect(()=>buildSiteRamp(pick([top[0],...top]),b)).toThrow();
  expect(()=>buildSiteRamp(a,a)).toThrow(/run/);
  expect(()=>buildSiteRamp(a,pick([[9,-1.5,1.45],...bottom.slice(1)]))).toThrow(/cross/);
  expect(()=>buildSiteRamp(a,pick([[9,-2,1.52],...bottom.slice(1)]))).toThrow(/width/);
  expect(()=>buildSiteRamp(a,pick(bottom.map(([x,y,z])=>[x,y+1,z])))).toThrow(/square/);
  expect(()=>buildSiteRamp(a,pick([[9,-1.5,NaN],...bottom.slice(1)]))).toThrow(/nonfinite/);
});

import { recessedRamp } from "../rhino/recessedRamp";
import { resolveCommandInput } from "../rhino/commands";

const curves = [{id:"top",...pick(top).boundary},{id:"bottom",...pick(bottom).boundary}];
const ids = ["top","bottom"];
it("uses explicit one-based edges and selection order, rejecting back-facing edges",()=>{
  const {rawArgs} = resolveCommandInput("RecessedRamp edgeb=1 EdgeA = 1")!;
  expect(recessedRamp(rawArgs,curves,ids).slope).toBeCloseTo(-0.05);
  expect(recessedRamp(rawArgs,curves,["bottom","top"]).slope).toBeCloseTo(0.05);
  expect(()=>recessedRamp("EdgeA=3 EdgeB=1",curves,ids)).toThrow(/facing/);
  expect(()=>recessedRamp(rawArgs,curves,["top","top"])).toThrow();
  expect(()=>recessedRamp(rawArgs,curves.slice(1),ids)).toThrow();
});
it.each(["","EdgeA=1","1 1","EdgeA=0 EdgeB=1","EdgeA=1 EdgeA=2","EdgeA=1 EdgeB=1.2","EdgeA=1 EdgeB=1 foo"])
  ("does not guess the edge pair: %s",value=>expect(()=>recessedRamp(value,curves,ids)).toThrow());
