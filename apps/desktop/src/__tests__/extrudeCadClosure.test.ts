import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { computeMeshStats, extrudeCurveLocal } from "../core/geometry/localOps";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { applyInteractivePoint, computeInteractivePreview, startInteractiveSession } from "../rhino/interactive";

// Real importer, closed flag only: the scene polyline carries an explicit end sample.
const plan = [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"LWPOLYLINE",8,"SLAB",90,4,70,1,10,0,20,0,10,6000,20,0,10,6000,20,4000,10,0,20,4000,
  0,"ENDSEC",0,"EOF","",
].join("\n");
const slab = cadDocumentToScene(parseDxfText(plan)).curves[0];
const [a,b,c,d] = slab.points;

it.each([0.15,-0.15])("extrudes the imported 6×4 slab once around its perimeter at %s m", height => {
  const original = structuredClone(slab);
  expect(slab.closed).toBe(true);
  expect(slab.points).toEqual([a,b,c,d,a]);
  const mesh = extrudeCurveLocal(slab, height);
  const stats = computeMeshStats(mesh);
  expect(stats.triangles).toBe(16); // four side quads plus two four-triangle caps
  expect(hasClosedTriangleShell(mesh)).toBe(true);
  expect(stats.area).toBeCloseTo(51, 10);
  expect(stats.volume).toBeCloseTo(3.6, 10);
  expect(mesh).toEqual(extrudeCurveLocal({...slab,points:[a,b,c,d]},height));
  const session = startInteractiveSession("ExtrudeCrv", {}, [slab.id!], slab);
  expect(computeInteractivePreview(session,[0,0,height],[]).meshes[0].positions).toEqual(mesh.positions);
  expect(applyInteractivePoint(session,[0,0,height],"SLAB",[]).newMeshes![0].indices).toEqual(mesh.indices);
  expect(slab).toEqual(original);
});

it("does not weld a nearby endpoint or cap an open curve", () => {
  const near = {...a,y:0.0001};
  const mesh = extrudeCurveLocal({...slab,points:[a,b,c,d,near]},1);
  expect(computeMeshStats(mesh).triangles).toBe(20);
  expect(hasClosedTriangleShell(mesh)).toBe(true);
  expect(computeMeshStats(extrudeCurveLocal({...slab,closed:false},1)).triangles).toBe(8);
  expect(computeMeshStats(extrudeCurveLocal({...slab,closed:false,points:[a,b]},1)).triangles).toBe(2);
});

it("refuses repeated or degenerate profiles before preview or commit", () => {
  for (const points of [[a,b,a],[a,b,c,d,a,a],[a,b,b,c,d,a],[a,b,c,b,d,a],
    [a,b,{...b,x:12},a],[a,b,c,d,{...a,z:1}],[a,b,{...c,x:NaN},d]]) {
    const curve = {...slab,points};
    const session = startInteractiveSession("ExtrudeCrv", {}, [slab.id!], curve);
    expect(extrudeCurveLocal(curve,1).positions).toHaveLength(0);
    expect(computeInteractivePreview(session,[0,0,1],[]).meshes).toHaveLength(0);
    expect(applyInteractivePoint(session,[0,0,1],"SLAB",[]).status).toBe("cancel");
  }
});

it.each([2,-2])("can create only the sidewalls of a closed profile at signed height %s", height => {
  const original = structuredClone(slab);
  const open = extrudeCurveLocal(slab, height, false);
  expect(computeMeshStats(open).triangles).toBe(8);
  expect(computeMeshStats(open).area).toBeCloseTo(40);
  expect(hasClosedTriangleShell(open)).toBe(false);
  expect(new Set(open.positions.map(p => p[2]))).toEqual(new Set([0,height]));
  expect(slab).toEqual(original);
  expect(hasClosedTriangleShell(extrudeCurveLocal(slab, height))).toBe(true);
});
