import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const dxf = [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"3DFACE",8,"SLAB",10,0,20,0,30,450,11,6000,21,0,31,450,
  12,6000,22,3000,32,450,13,0,23,3000,33,450,
  0,"ENDSEC",0,"EOF","",
].join("\n");

it("saves and reopens a 3DFACE as two upward triangles without inventing a closed solid", () => {
  const {meshes} = cadDocumentToScene(parseDxfText(dxf));
  expect(meshes).toHaveLength(1);
  const existing = {id:"axis",kind:"Line" as const,closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};
  const raw = serializeOpenRhinoProjectStrict({meshes,curves:[existing]});
  const opened = deserializeOpenRhinoProject(raw);
  if (!opened.ok) throw Error(opened.error);
  expect(opened.project.curves[0].points).toEqual(existing.points);
  expect(opened.project.meshes).toEqual(meshes);
  const {indices,positions,layer,normals,edges} = meshes[0];
  expect(layer).toBe("SLAB");
  expect(indices.map(i=>positions[i])).toEqual([
    [0,0,.45],[6,0,.45],[6,3,.45], [0,0,.45],[6,3,.45],[0,3,.45],
  ]);
  expect(normals).toHaveLength(positions.length);
  expect(normals.every(n=>n[2]===1)).toBe(true);
  expect(edges).toHaveLength(8);
});
it("does not double a triangular face with a repeated DXF fourth vertex", () => {
  const tri = dxf.replace("13\n0\n23","13\n6000\n23");
  const {meshes} = cadDocumentToScene(parseDxfText(tri));
  expect(meshes[0].indices).toHaveLength(3);
  expect(meshes[0].edges).toHaveLength(6);
});
