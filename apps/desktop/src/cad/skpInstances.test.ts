import { expect, it } from "vitest";
import { createVff } from "openskp";
import { importSkpBytes } from "./skpExchange";

const options = { preserveComponentGroups: true };
function assembly() {
  const b = createVff();
  const visible = b.addLayer("Furniture");
  const hidden = b.addLayer("Hidden", {hidden:true});
  const chair = b.addComponentDefinition("Chair", d => {
    d.addFace([[0,0,0],[10,0,0],[0,10,0]]);
    d.addPolyline([[0,0,4],[10,0,4]]);
  });
  const row = b.addComponentDefinition("Row", d => {
    d.addInstance(chair, {layer:visible, translation:[0,10,0]});
  });
  b.addFace([[0,0,2],[0,1,2],[1,0,2]]);
  b.addInstance(row,{name:"ROOT / A", translation:[10,0,0]});
  b.addInstance(row,{name:"ROOT / A", hidden:true});
  b.addInstance(row,{name:"ROOT / A", layer:hidden});
  b.addInstance(row,{name:"ROOT / A", translation:[20,0,0]});
  return b.toBytes();
}

it("isolates same-name occurrences by original index, prunes hidden parents and excludes root faces", () => {
  const batch = importSkpBytes(assembly(), options);
  expect(batch.owners).toEqual([
    {path:"root/0", name:"ROOT / A", meshIndices:[1], curveIndices:[0]},
    {path:"root/3", name:"ROOT / A", meshIndices:[2], curveIndices:[1]},
  ]);
  expect(batch.meshes).toHaveLength(3);
  expect(batch.curves).toHaveLength(2);
  expect(batch.meshes[1].layer).toBe("Furniture");
  expect(batch.curves[1].points[0].x).toBeCloseTo(0.508);
  expect(batch.curves[1].points[0].y).toBeCloseTo(0.254);
  expect(batch.curves[1].points[0].z).toBeCloseTo(0.1016);
});

it("never publishes references to rejected meshes or empty groups", () => {
  const batch = importSkpBytes(assembly(), {...options, maxVertices:1});
  expect(batch.owners).toEqual([]);
  expect(batch.meshes).toHaveLength(0);
  expect(batch.curves).toHaveLength(0);
});

it("does not alter the baked default", () => {
  expect(importSkpBytes(assembly()).owners).toBeUndefined();
});

it("preserves the root face tag and does not surface a hidden root mesh", () => {
  for (const hidden of [false,true]) {
    const b = createVff();
    const layer = b.addLayer("Furniture", {hidden});
    b.addFace([[0,0,0],[1,0,0],[0,1,0]],{layer});
    const result = importSkpBytes(b.toBytes(), options);
    expect(result.meshes.map(m=>m.layer)).toEqual(hidden ? [] : ["Furniture"]);
  }
});

it("retains valid neighbors when mixed hidden face tags cannot be separated by material", () => {
  const b = createVff();
  const layer = b.addLayer("Hidden", {hidden:true});
  b.addFace([[0,0,0],[1,0,0],[0,1,0]], {layer});
  b.addFace([[0,0,1],[1,0,1],[0,1,1]]);
  b.addGroup("Neighbor", d => d.addFace([[0,0,2],[1,0,2],[0,1,2]]));
  const result = importSkpBytes(b.toBytes(), options);
  expect(result.meshes.map(m=>m.name)).toEqual(["Neighbor"]);
  expect(result.skipped.some(s=>s.reason.includes("hidden"))).toBe(true);
});

it("rejects a singular placement locally without dropping the neighboring component", () => {
  const b = createVff();
  const item = b.addComponentDefinition("Panel", d => {
    d.addFace([[0,0,0],[1,0,0],[0,1,0]]);
    d.addPolyline([[0,0,1],[1,0,1]]);
  });
  b.addInstance(item,{name:"Flat",matrix3x3:[1,0,0,0,1,0,0,0,0]});
  b.addInstance(item,{name:"Wall"});
  const result = importSkpBytes(b.toBytes(), options);
  expect(result.meshes.map(m=>m.name)).toEqual(["Wall"]);
  expect(result.owners?.map(o=>o.path)).toEqual(["root/1"]);
  expect(result.skipped.some(s=>s.name==="Flat" && /singular/i.test(s.reason))).toBe(true);
});

it("reverses winding and transforms normals on a mirror without mutating the shared resource", () => {
  const b = createVff();
  const panel = b.addComponentDefinition("Panel", d => d.addFace([[0,0,0],[1,0,0],[0,1,1]]));
  b.addInstance(panel, {matrix3x3:[-2,0,0,0,3,0,0,0,4]});
  b.addInstance(panel);
  const [mirror,normal] = importSkpBytes(b.toBytes(), options).meshes;
  const [i,j,k] = normal.indices;
  expect(mirror.indices).toEqual([i,k,j]);
  const [x,y,z] = mirror.normals[0];
  expect(Math.hypot(x,y,z)).toBeCloseTo(1);
  expect(y*3+z*4).toBeCloseTo(0);
});

it("bounds diagnostics from repeated rejected geometry, preserving the true skipped count", () => {
  const b = createVff();
  const panel = b.addComponentDefinition("Panel", d => d.addFace([[0,0,0],[5,0,0],[0,5,0]]));
  for (let i=0; i<260; ++i) b.addInstance(panel, {translation:[i,0,0]});
  const result = importSkpBytes(b.toBytes(), {...options, maxVertices:1});
  expect(result.skippedCount).toBe(260);
  expect(result.skipped.length).toBeLessThanOrEqual(256);
  expect(result.warnings.length).toBeLessThanOrEqual(256);
});

it("does not group a partially imported component", () => {
  const result = importSkpBytes(assembly(), {...options, maxVertices:6});
  expect(result.meshes).toHaveLength(2);
  expect(result.curves).toHaveLength(0);
  expect(result.owners).toEqual([]);
});
