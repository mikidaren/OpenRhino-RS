import {describe,it,expect} from "vitest";
import {auditCoplanarMeshOverlap} from "./coplanarAudit";
import type {AuditMesh} from "./coplanarAudit";

function square(id:string, x=0, y=0, z=0, layer="surface"): AuditMesh {
  return {id, layer, positions:[[x,y,z],[x+1,y,z],[x+1,y+1,z],[x,y+1,z]], indices:[0,1,2,0,2,3]};
}

describe("read-only coplanar archive audit",()=>{
  it("reports overlapping area between mesh owners, not their own diagonals, and preserves JSON exactly",()=>{
    const input=Object.freeze([Object.freeze(square("a")),Object.freeze(square("b",.5,0,0,"source"))]);
    const json=JSON.stringify(input);
    const out=auditCoplanarMeshOverlap(input);
    expect(out.overlaps).toEqual([expect.objectContaining({meshA:"a",meshB:"b",axis:2,areaM2:.5})]);
    expect(out.completed).toBe(true);
    expect(JSON.stringify(input)).toBe(json);
  });
  it("separates near but distinct supports and respects an explicit plane tolerance",()=>{
    const input=[square("a"),square("far",0,0,1e-4),square("near",0,0,2e-6)];
    expect(auditCoplanarMeshOverlap(input).overlaps).toEqual([]);
    const found=auditCoplanarMeshOverlap(input,{planeToleranceM:5e-6}).overlaps;
    expect(found).toEqual([expect.objectContaining({meshA:"a",meshB:"near",depthRangeM:[0,2e-6],maxPlaneSeparationM:2e-6})]);
  });
  it("does not classify a shared edge as a coincident surface; hidden mesh mask wins",()=>{
    const out=auditCoplanarMeshOverlap([square("a"),square("touch",1),square("hidden")],{hiddenMeshIds:new Set(["hidden"])});
    expect(out.overlaps).toEqual([]);
    expect(out.hiddenMeshes).toBe(1);
    expect(out.examinedTriangles).toBe(4);
  });
  it("accepts either winding and avoids signed-area cancellation at remote CAD coordinates",()=>{
    const a=square("a",40_000_000,5_000_000);
    const b={...square("b",40_000_000.5,5_000_000),indices:[2,1,0,3,2,0]};
    expect(auditCoplanarMeshOverlap([a,b]).overlaps[0].areaM2).toBeCloseTo(.5,10);
  });
  it("reports unsupported angled triangles and malformed indexed geometry without letting them match",()=>{
    const diag:AuditMesh={id:"angled",positions:[[0,0,0],[1,0,0],[1,1,1]],indices:[0,1,2]};
    const malformed:AuditMesh={id:"bad",positions:[[0,0,0],[1,0,0],[1,1,0]],indices:[0,1,5]};
    const out=auditCoplanarMeshOverlap([square("a"),diag,malformed]);
    expect(out.unsupportedTriangles).toBe(1);
    expect(out.invalidTriangles).toBe(1);
    expect(out.overlaps).toEqual([]);
  });
  it("can isolate cross-layer clashes without dropping same-layer checks by default",()=>{
    const input=[square("a"),square("b"),square("c",0,0,0,"source")];
    expect(auditCoplanarMeshOverlap(input).overlaps).toHaveLength(3);
    expect(auditCoplanarMeshOverlap(input,{crossLayerOnly:true}).overlaps.map(q=>[q.meshA,q.meshB])).toEqual([["a","c"],["b","c"]]);
  });
  it("filters report-sized intersections and exposes a depleted comparison budget",()=>{
    const input=[square("a"),square("b",.5),square("c",.25)];
    expect(auditCoplanarMeshOverlap(input.slice(0,2),{minAreaM2:.51}).overlaps).toEqual([]);
    const truncated=auditCoplanarMeshOverlap(input,{maxComparisons:1});
    expect(truncated.completed).toBe(false);
    expect(truncated.comparisons).toBe(1);
  });
});
