import { expect, it } from "vitest";
import { planLastSelection } from "../app/globalSelection";
import { stageCurveBlockMoves } from "../app/curveBlockMove";
import { restoreBlockLinks } from "../app/blockTransaction";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { packedCadProofImport } from "../viewport/packedCadViewportProof";
import { allocateCadIds } from "./allocateCadIds";
import { importArrival } from "./importArrival";
import { stageDxfLineBlocks } from "./stageDxfLineBlocks";
import { cadDocumentToScene, parseDxfText } from "./tomoCad";

const drawing = (extra: (string | number)[] = []) => parseDxfText([
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
  0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,2,
  0,"LAYER",2,"PLAN",70,0,62,7,6,"CONTINUOUS",
  0,"LAYER",2,"TRIM",70,0,62,7,6,"CONTINUOUS",0,"ENDTAB",0,"ENDSEC",
  0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"DOOR",10,1000,20,0,30,100,
  0,"LINE",8,"0",10,1000,20,0,30,100,11,2000,21,0,31,100,
  0,"LINE",8,"TRIM",10,2000,20,0,30,100,11,2000,21,500,31,100,
  ...extra,0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"INSERT",2,"DOOR",8,"PLAN",10,8000,20,9000,30,200,41,2,42,2,43,2,50,90,
  0,"LINE",8,"PLAN",10,0,20,0,11,1000,21,1000,
  0,"INSERT",2,"DOOR",8,"PLAN",10,15000,20,6500,30,200,50,180,
  0,"ENDSEC",0,"EOF","",
].join("\n"));

it.each([false,true])("round trips repeated line blocks, centered=%s", centerToOrigin => {
  const doc = drawing();
  const batch = allocateCadIds(cadDocumentToScene(doc, {centerToOrigin}), ["cad-crv-00001"]);
  const before = structuredClone(batch.curves);
  const proposal = stageDxfLineBlocks(doc, batch, [], ["cad-block","dxf door"]);
  expect(proposal).not.toBeNull();
  if (!proposal) throw Error("missing ownership");
  const { blocks, blockInstances } = proposal;
  expect(blocks.map(b => b.name)).toEqual(["DXF DOOR-2"]);
  expect(blockInstances.map(b => b.id)).toEqual(["cad-block-2","cad-block-3"]);
  expect(blockInstances.map(b => b.objectIds)).toEqual([
    [before[0].id,before[1].id], [before[3].id,before[4].id],
  ]);
  const arrival = importArrival(batch,[]);
  expect(planLastSelection({selectedMeshIds:[],selectedCurveIds:[]}, false, {
    meshes:[], curves:[{id:"old"},...batch.curves], hiddenMeshes:[], hiddenCurves:[],
    lockedMeshes:[], lockedCurves:[],
  }, arrival.selectedCurveIds, [])?.patch.selectedCurveIds).toEqual(before.map(c=>c.id));
  expect(packedCadProofImport("door.dxf", doc.entityBreakdown, batch)).toBe(false);
  const file = deserializeTomo3DProject(serializeTomo3DProjectStrict({
    blocks, blockInstances, curves:batch.curves, meshes:[],
  }));
  if (!file.ok) throw Error("project reopen failed");
  expect(file.project.blocks).toEqual(blocks);
  expect(file.project.blockInstances).toEqual(blockInstances);
  const scene = { blocks:file.project.blocks!, blockInstances:file.project.blockInstances!,
    curves:file.project.curves, meshes:file.project.meshes };
  expect(restoreBlockLinks({ ...scene, sceneCurves:scene.curves, sceneMeshes:scene.meshes }).ok).toBe(true);
  const delta: [number,number,number] = [1,2,3];
  const move = stageCurveBlockMoves(scene, blockInstances[0].objectIds, delta, new Set());
  if (!move.ok) throw Error(move.error);
  expect(move.moved.size).toBe(2);
  expect(move.instances[1]).toEqual(blockInstances[1]);
  expect(move.moved.get(before[0].id!)!.points[0]).toEqual({
    x:before[0].points[0].x+1,y:before[0].points[0].y+2,z:before[0].points[0].z+3,
  });
  expect(batch.curves).toEqual(before);
  // Ordinary Delete currently removes world curves without updating owners.
  const survivors = scene.curves.filter(c => !blockInstances[0].objectIds.includes(c.id ?? ""));
  expect(restoreBlockLinks({ ...scene, sceneCurves:survivors, sceneMeshes:scene.meshes }).ok).toBe(false);
});

it("leaves filtered, hidden, locked, unread and drifted members on the ordinary import path", () => {
  const doc = drawing(), partial = cadDocumentToScene(doc,{includeLayers:["PLAN"]});
  expect(partial.curves).toHaveLength(3);
  expect(stageDxfLineBlocks(doc,partial,[],[])).toBeNull();
  const full = cadDocumentToScene(doc);
  expect(stageDxfLineBlocks(doc,full,[{name:"TRIM",color:[0,0,0],layerHidden:{meshIds:[],curveIds:[]}}],[])).toBeNull();
  expect(stageDxfLineBlocks(doc,full,[{name:"TRIM",color:[0,0,0],layerLocked:{meshIds:[],curveIds:[]}}],[])).toBeNull();
  const unread = drawing([0,"ATTDEF",1,"unconverted"]);
  expect(stageDxfLineBlocks(unread,cadDocumentToScene(unread),[],[])).toBeNull();
  full.curves[0].points[0].x += 0.01;
  expect(stageDxfLineBlocks(doc,full,[],[])).toBeNull();
});
