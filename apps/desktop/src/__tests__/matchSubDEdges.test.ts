import { describe, expect, it } from "vitest";
import { createSubDPlaneCage as plane } from "../core/geometry/subd";
import { matchSubDEdges as match } from "../core/geometry/matchSubDEdges";

describe("MatchSubD explicit edge chains", () => {
  const source = () => plane(4,2,2,1);
  const target = () => plane(4,2,2,1,[0,2.25,0]);
  const top = [[3,4],[5,4]] as const;
  const bottom = [[2,1],[1,0]] as const;

  it("moves only selected controls and distinguishes the open smoothed endpoint residual", () => {
    const a = source(), b = target();
    a.creases = [[0,1]];
    const originals = structuredClone([a,b]);
    const result = match(a,top,b,bottom);
    expect(result.pairs).toEqual([[3,0],[4,1],[5,2]]);
    expect(result.reversed).toBe(true);
    expect(result.cage.vertices.slice(3)).toEqual(b.vertices.slice(0,3));
    expect(result.cage.vertices.slice(0,3)).toEqual(a.vertices.slice(0,3));
    expect(result.sample?.maxGap).toBeGreaterThan(0);
    result.cage.faces[0][0] = 55;
    result.cage.vertices[3][0] = 99;
    result.cage.creases![0][0] = 99;
    expect([a,b]).toEqual(originals);
  });

  it("rotates the target seam and reverses a closed ring at the same knot", () => {
    const a = plane(6,4,1,1), b = plane(6,4,1,1,[0,0,0.25]);
    const result = match(a,[[0,1],[1,3],[3,2],[2,0]],b,
      [[3,1],[1,0],[0,2],[2,3]],{seam:"nearestVertex",direction:"reverse"});
    expect(result.closed).toBe(true);
    expect(result.pairs).toEqual([[0,0],[1,1],[3,3],[2,2]]);
    expect(result.sample).toEqual({level:2,maxGap:0});
  });

  it("preserves an explicitly chosen single-edge orientation and rejects inversion", () => {
    expect(match(source(),[[3,4]],target(),[[0,1]],{direction:"asPicked"}).pairs).toEqual([[3,0],[4,1]]);
    expect(()=>match(source(),top,target(),bottom,{direction:"asPicked"})).toThrow(/invert/);
    expect(()=>match(source(),top,source(),bottom)).toThrow(/collapse/);
  });

  it("rejects interior, phantom, disconnected, duplicate and mismatched chains", () => {
    for (const edge of [[[1,4]],[[0,5]],[[0,1],[2,5]],[[0,1],[1,0]],[[0,1]]] as const)
      expect(()=>match(source(),edge,target(),bottom)).toThrow();
    const a = source();
    expect(()=>match(a,top,a,bottom)).toThrow(/distinct/);
    expect(()=>match(source(),top,target(),bottom,{seam:"nearestVertex"})).toThrow(/closed/);
    expect(()=>match(source(),top,target(),bottom,{ MatchTangents:true } as never)).toThrow(/Unsupported/);
    const bad = target();
    bad.vertices[2][0] = NaN;
    expect(()=>match(source(),top,bad,bottom)).toThrow(/Nonfinite/);
  });

  it("declines expansive smooth sampling without presenting a false zero",()=>{
    const a=plane(32,32,32,32), b=plane(32,32,32,32,[0,32.5,0]);
    a.level = b.level = 4;
    expect(match(a,[[1056,1057]],b,[[0,1]]).sample).toBeNull();
  });
});
