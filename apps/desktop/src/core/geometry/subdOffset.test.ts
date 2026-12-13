import { describe, expect, it } from "vitest";
import { addPt, crossPt, lengthPt, scalePt, subPt, type Pt } from "./math";
import { createSubDPlaneCage, createSubDBoxCage, subdivideOnce, type SubDCage } from "./subd";
import { offsetSubDControlPoints } from "./subdOffset";

const opts = { offset:"ControlPoints", distance:2 } as const;

describe("OffsetSubD, signed control-point copies", () => {
  it("translates an inclined sheet by its signed normal, preserving topology and authored weights", () => {
    const c = {...createSubDPlaneCage(10,6,2,1,[30,-20,5]),materialId:"roof"};
    c.vertices = c.vertices.map(([x,y])=>[x,y,2*x-3*y]);
    c.creases = [[0,1]];
    c.softCreases = [[1,4,.25,3]];
    const before = JSON.stringify(c);
    const [back,front] = offsetSubDControlPoints(c,{...opts,distance:-2, bothSides:true});
    for (const [result,sign] of [[back,-1],[front,1]] as const) {
      const delta = scalePt([-2,3,1],2*sign/Math.sqrt(14));
      expect(result.materialId).toBe("roof");
      expect(result.creases).toEqual(c.creases);
      expect(result.softCreases).toEqual(c.softCreases);
      expect(result.faces).toEqual(c.faces);
      const refined = subdivideOnce(result), original = subdivideOnce(c);
      for (const [i,p] of refined.vertices.entries())
        expect(lengthPt(subPt(p,addPt(original.vertices[i],delta)))).toBeLessThan(1e-10);
    }
    back.faces[0].reverse(); back.color[0] = 0; back.softCreases![0][2] = 4; back.creases![0][0] = 3;
    expect(JSON.stringify(c)).toBe(before);
    expect(front.softCreases).toEqual(c.softCreases);
  });

  it("follows oriented triangle normals and not a radial direction", () => {
    const c = createSubDPlaneCage(2,2,1,1);
    c.vertices = [[10,20,3],[14,20,4],[11,25,2]];
    c.faces = [[0,1,2]];
    const n = crossPt([4,0,1],[1,5,-1]);
    const [front] = offsetSubDControlPoints(c,opts);
    c.faces[0].reverse();
    const [back] = offsetSubDControlPoints(c,opts);
    for (let i=0;i<3;i++) {
      expect(lengthPt(subPt(front.vertices[i],addPt(c.vertices[i],scalePt(n,2/lengthPt(n)))))).toBeLessThan(1e-10);
      expect(lengthPt(subPt(addPt(front.vertices[i],back.vertices[i]),scalePt(c.vertices[i],2)))).toBeLessThan(1e-10);
    }
  });

  it("moves a pitched roof's eaves along the slope normals and its shared ridge along the averaged normal", () => {
    const roof = createSubDPlaneCage(4,6,2,1);
    roof.vertices = roof.vertices.map(([x,y])=>[x,y,2-Math.abs(x)]);
    const [copy] = offsetSubDControlPoints(roof,opts);
    expect(copy.vertices[0][0]).toBeCloseTo(-2-Math.SQRT2);
    expect(copy.vertices[1]).toEqual([0,-3,4]);
    expect(copy.vertices[2][0]).toBeCloseTo(2+Math.SQRT2);
    for (const [i,p] of copy.vertices.entries()) expect(lengthPt(subPt(p,roof.vertices[i]))).toBeCloseTo(2,10);
  });

  it("keeps control displacement distinct from face distance on a closed cube; rejects collapse even if orientation recovers", () => {
    const c = createSubDBoxCage(2,2,2);
    const [copy] = offsetSubDControlPoints(c,opts);
    expect(copy.vertices[0][0]).toBeCloseTo(-1-2/Math.sqrt(3),10);
    const initial = JSON.stringify(c);
    for (const distance of [-Math.sqrt(3), -2, -10]) {
      expect(()=>offsetSubDControlPoints(c,{...opts,distance})).toThrow();
    }
    expect(()=>offsetSubDControlPoints(c,{...opts,bothSides:true})).toThrow();
    expect(JSON.stringify(c)).toBe(initial);
  });

  it("refuses disconnected vertex fans, shared directed edges, nonmanifold edges, folds, invalid or unused vertices", () => {
    const c = createSubDPlaneCage(4,4,1,1);
    function check(vertices:Pt[],faces:number[][]) {
      const source:SubDCage = {...c,vertices,faces};
      expect(()=>offsetSubDControlPoints(source,opts)).toThrow();
    }
    const p:Pt[] = [[0,0,0],[1,0,0],[0,1,0],[-1,0,0],[0,-1,0]];
    check(p,[[0,1,2],[0,3,4]]);
    check(p.slice(0,4),[[0,1,2],[0,3,2]]);
    check(p,[[0,1,2],[1,0,4],[0,1,3]]);
    check(p,[[0,1,2]]);
    check(p.slice(0,3),[[0,1,1]]);
    check(p.slice(0,3),[[0,1,3]]);
    check([[0,0,0],[1,0,0],[2,0,0]],[[0,1,2]]);
    check([[0,0,0],[1,0,0],[NaN,1,0]],[[0,1,2]]);
    check(c.vertices,[[0,1,2,3]]);
  });

  it("does not silently accept SurfacePoints, caps, unknown options or invalid distances", () => {
    const c = createSubDPlaneCage(2,2,1,1);
    for (const distance of [0,NaN,Infinity,-Infinity]) expect(()=>offsetSubDControlPoints(c,{...opts,distance})).toThrow();
    for (const extra of [{offset:"SurfacePoints"},{solid:true},{capEdges:"Crease"},{bothSides:"No"},{deleteInput:true}])
      expect(()=>offsetSubDControlPoints(c,{...opts,...extra} as typeof opts)).toThrow();
  });
});
