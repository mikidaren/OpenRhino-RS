import {expect,it,vi} from "vitest";
import {Group,Mesh,LineSegments,Points,Vector3} from "three";
import {syncExactCopyGhostPreview} from "./exactCopyGhostPreview";
import type {TriMeshData} from "../types/blueprint";

const source:TriMeshData={id:"native-selected",name:"Native",layer:"Preview",color:[94,234,212],
  positions:[[0,0,0],[2,0,0],[0,2,0],[5,2,1]],normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,0]],indices:[0,1,2],
  edges:[[0,0,0],[2,0,0],[2,0,0],[0,2,0],[0,2,0],[0,0,0]],previewPointCount:1};
const base:[number,number,number]=[10,0,0];
it("keeps every true translated native ghost and shares immutable GPU buffers across stages, pointer moves and undo",()=>{
  const overlay=new Group();
  const picked:[number,number,number][]=[base,[14,0,0],[20,0,0]];
  syncExactCopyGhostPreview(overlay,{source,cursor:[30,0,0],picked});
  const root=overlay.getObjectByName("exact-copy-ghost")!;
  const rows=root.children.filter(o=>o.name.startsWith("exact-copy-placement"));
  expect(rows).toHaveLength(3);expect(rows.map(o=>o.position.toArray())).toEqual([[20,0,0],[4,0,0],[10,0,0]]);
  const meshes=rows.map(r=>r.children.find(o=>o instanceof Mesh) as Mesh);
  const wires=rows.map(r=>r.children.find(o=>o instanceof LineSegments) as LineSegments);
  const points=rows.map(r=>r.children.find(o=>o instanceof Points) as Points);
  expect(meshes.every(m=>m.geometry===meshes[0].geometry)).toBe(true);
  expect(wires.every(m=>m.geometry===wires[0].geometry)).toBe(true);
  expect(points.every(m=>m.geometry===points[0].geometry)).toBe(true);
  expect(meshes[0].geometry.getAttribute("position").count).toBe(3);
  expect(points[0].geometry.getAttribute("position").count).toBe(1);
  overlay.updateMatrixWorld(true);
  expect(wires[1].localToWorld(new Vector3(2,0,0)).toArray()).toEqual([6,0,0]);
  const dispose=[meshes[0].geometry,wires[0].geometry,points[0].geometry].map(g=>vi.spyOn(g,"dispose"));
  syncExactCopyGhostPreview(overlay,{source,cursor:[31,1,0],picked});
  expect(root.children.filter(o=>o.name.startsWith("exact-copy-placement"))).toEqual(rows);
  expect(rows[0].position.toArray()).toEqual([21,1,0]);
  syncExactCopyGhostPreview(overlay,{source,cursor:[31,1,0],picked:[base,[14,0,0]]});
  expect(root.children.filter(o=>o.name.startsWith("exact-copy-placement"))).toEqual(rows.slice(0,2));
  expect(dispose.every(s=>s.mock.calls.length===0)).toBe(true);
  syncExactCopyGhostPreview(overlay,undefined);
  expect(overlay.children).toHaveLength(0);
  expect(dispose.every(s=>s.mock.calls.length===1)).toBe(true);
});
