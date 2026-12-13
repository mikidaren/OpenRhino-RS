import { it, expect } from "vitest";
import { allocateCadIds } from "../cad/allocateCadIds";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const dxf = [
  0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"UNIT",10,0,20,0,30,0,
  0,"LINE",8,"A",10,0,20,0,11,1,21,0,0,"ENDBLK",0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",0,"INSERT",8,"A",2,"UNIT",10,2,20,4,30,0,
  0,"TEXT",8,"TAG",10,2,20,4,40,1,1,"入口 Entry",
  0,"POINT",8,"TAG",10,2,20,3,
  0,"3DFACE",8,"SLAB",10,0,20,0,11,6,21,0,12,6,22,3,13,0,23,3,
  0,"ENDSEC",0,"EOF","",
].join("\n");

it("appends the same flattened INSERT, mesh and markers twice without aliasing or changing the source", () => {
  const a = cadDocumentToScene(parseDxfText(dxf));
  const before = JSON.stringify(a);
  const firstIds = [...a.curves,...a.meshes,...a.annotations].map(i => i.id);
  expect(firstIds).toHaveLength(4);
  const b = allocateCadIds(a, [...firstIds, a.meshes[0].id + "-2"]);
  const ids = [...firstIds, ...[...b.curves,...b.meshes,...b.annotations].map(i => i.id)];
  expect(new Set(ids).size).toBe(8);
  expect(ids).not.toContain(a.meshes[0].id + "-2");
  expect(JSON.stringify(a)).toBe(before);
  const raw = serializeOpenRhinoProjectStrict({
    curves:[...a.curves,...b.curves], meshes:[...a.meshes,...b.meshes],
    annotations:[...a.annotations,...b.annotations],
    groups:[{name:"First",ids:[a.meshes[0].id]}],
    blocks:[{name:"Existing",basePoint:[0,0,0],meshes:a.meshes,curves:[]}],
    blockInstances:[{id:"owner",blockName:"Existing",insertion:[0,0,0],scale:1,angleDeg:0,objectIds:[a.meshes[0].id]}],
  });
  const out = deserializeOpenRhinoProject(raw);
  if (!out.ok) throw Error(out.error);
  expect(out.project.groups?.[0].ids).toEqual([a.meshes[0].id]);
  expect(out.project.curves.map(c=>c.points)).toEqual([a.curves[0].points,a.curves[0].points]);
  expect(out.project.annotations).toEqual([...a.annotations,...b.annotations]);
  expect(out.project.blockInstances).toMatchObject([{id:"owner",blockName:"Existing",objectIds:[a.meshes[0].id]}]);
});
