import { Ray, Vector3 } from "three";
import { expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../../types/blueprint";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { boxWallOpening } from "./boxWallOpening";
import { type Pt, crossPt, dotPt, subPt, toVec3 } from "./math";
import { makeBox, meshTriangles } from "./meshBuilders";
import { triangleMetrics } from "./triangleMetrics";

function fixture(throughX = false, side = 0) {
  const xyz = (width: number, depth: number, z: number): Pt =>
    throughX ? [depth,width,z] : [width,depth,z];
  const wall = { ...makeBox(...xyz(6,.2,3.3), toVec3(xyz(3,.1,1.65))),
    id:"wall", layer:"A", name:"Wall", roughness:.4 };
  const outline: CurveData = { id:"window", layer:"A", kind:"Polyline", closed:true,
    points:[[2.2,.9],[3.2,.9],[3.2,2.1],[2.2,2.1]].map(([x,z]) => toVec3(xyz(x,side,z))) };
  return {wall, outline, xyz};
}

function checkTopology(mesh: TriMeshData) {
  expect(hasClosedTriangleShell(mesh)).toBe(true);
  const {signedVolume, surfaceArea} = triangleMetrics(mesh.positions, mesh.indices);
  expect(signedVolume).toBeCloseTo(3.72,10);
  expect(surfaceArea).toBeCloseTo(41.8,10);
  const vertices = new Set(mesh.positions.map(p => p.join()));
  const edges = new Map<string,number>();
  for (const tri of meshTriangles(mesh)) {
    const [a,b,c] = tri.map(i => mesh.positions[i]);
    const n = crossPt(subPt(b,a),subPt(c,a));
    for (const k of tri) expect(dotPt(n,mesh.normals[k])).toBeGreaterThan(0);
    tri.forEach((v,i) => {
      const key = [mesh.positions[v].join(),mesh.positions[tri[(i+1)%3]].join()].sort().join("|");
      edges.set(key,(edges.get(key) ?? 0)+1);
    });
  }
  expect(new Set(edges.values())).toEqual(new Set([2]));
  expect([vertices.size,edges.size,mesh.indices.length/3]).toEqual([16,48,32]);
  expect(vertices.size-edges.size+mesh.indices.length/3).toBe(0);
  expect(mesh.edges).toHaveLength(48); // 24 real edges, no cap diagonals
}

it.each([[false,0],[false,.2],[true,0],[true,.2]] as const)(
  "cuts through a box wall (through X %s, picked side %s)", (throughX,side) => {
    const {wall,outline,xyz} = fixture(throughX,side);
    if (side) {
      outline.points.reverse();
      outline.points.push(outline.points[0]);
      outline.kind = "Rectangle";
    }
    const before = structuredClone({wall,outline});
    const mesh = boxWallOpening(wall,outline)!;
    expect({wall,outline}).toEqual(before);
    expect(mesh).toMatchObject({id:"wall",name:"Wall",layer:"A",roughness:.4});
    checkTopology(mesh);

    function cast(origin: Pt, direction: Pt) {
      const ray = new Ray(new Vector3(...origin),new Vector3(...direction));
      return meshTriangles(mesh).flatMap(([a,b,c],i) => {
        const at = ray.intersectTriangle(new Vector3(...mesh.positions[a]), new Vector3(...mesh.positions[b]),
          new Vector3(...mesh.positions[c]), false, new Vector3());
        return at ? [{at,i}] : [];
      });
    }
    for (const u of [2.201,2.7,3.199]) for (const z of [.901,1.5,2.099]) {
      expect(cast(xyz(u,-1,z),xyz(0,1,0))).toHaveLength(0);
    }
    for (const [u,z] of [[2.199,1.5],[3.201,1.5],[2.7,.899],[2.7,2.101]]) {
      const hits = cast(xyz(u,-1,z),xyz(0,1,0));
      expect(hits).toHaveLength(2);
      for (const hit of hits) {
        const face = extractCoplanarFaceRegion(mesh,hit.i)!;
        expect(face.triangleIndices).toHaveLength(8);
        expect(face.area).toBeCloseTo(18.6,10);
      }
    }
    // From inside the void looking up: lintel underside, then outer roof.
    const up = cast(xyz(2.6,.1,1.5),xyz(0,0,1)).sort((a,b) => a.at.z-b.at.z);
    expect(up.map(h => h.at.z)).toEqual([2.1,3.3]);
    const lintel = extractCoplanarFaceRegion(mesh,up[0].i)!;
    expect(lintel.triangleIndices).toHaveLength(2);
    expect(lintel.normal[2]).toBe(-1);
    expect(lintel.area).toBeCloseTo(.2,10);
  });

it("does not infer a rectangle, project an off-face curve or close an opening against an edge", () => {
  const {wall,outline} = fixture();
  const [a,b,c,d] = outline.points;
  for (const points of [
    [a,b,c], [a,b,c,b], [a,c,b,d], [a,b,c,d,b],
    [{...a,x:2.3},b,c,d], [{...a,z:0}, {...b,z:0},c,d],
    [{...a,x:0},b,c,{...d,x:0}], [a,b,{...c,z:4},{...d,z:4}],
    [a,b,c,{...d,y:1e-12}], outline.points.map(p=>({...p,y:.1})),
    [a,b,{...c,x:NaN},d], [a,b,{...c,z:.9+1e-12},{...d,z:.9+1e-12}],
  ]) expect(boxWallOpening(wall,{...outline,points})).toBeNull();
  expect(boxWallOpening(wall,{...outline,closed:false})).toBeNull();
  expect(boxWallOpening(wall,{...outline,kind:"Nurbs"})).toBeNull();
  expect(boxWallOpening(wall,{...outline,layer:""})).toBeNull();
  expect(boxWallOpening(wall,{...outline,layer:"B"})).toEqual(boxWallOpening(wall,outline));
});

it("rejects invalid walls, an existing opening and collapsed render precision", () => {
  const {wall,outline} = fixture();
  expect(boxWallOpening({...wall,indices:wall.indices.slice(3)},outline)).toBeNull();
  const warped = structuredClone(wall);
  warped.positions[0][2] += .01;
  expect(boxWallOpening(warped,outline)).toBeNull();
  expect(boxWallOpening(boxWallOpening(wall,outline)!,outline)).toBeNull();
  const offset = 1e9;
  const distant = {...wall,positions:wall.positions.map(([x,y,z]):Pt=>[x+offset,y,z])};
  expect(boxWallOpening(distant,{...outline,points:outline.points.map(p=>({...p,x:p.x+offset}))})).toBeNull();
});
