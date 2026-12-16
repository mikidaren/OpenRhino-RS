import { expect,it,vi } from "vitest";
import { transformMeshLocal } from "../core/geometry/localOps";
import { deserializeTomo3DProject,serializeTomo3DProjectStrict } from "../core/projectIO";
import { canonicalFixture,canonicalOwner,exactCache,exactId,movedFirstPositions,secondPositions } from "./mixedOwnershipFixture.synthetic";
import { capture,untouched,landExactOnFixedReference,twoFloorCoordinates } from "./fixedReferenceMixed.fixture";
import { restoreCanonicalDocument } from "./rhino/exactDocument";
import { DocumentStore } from "./documentStore";
import type { CanonicalBody } from "../api/canonicalKernel";
const fileState=(s:ReturnType<DocumentStore<number>["getSnapshot"]>,authority:CanonicalBody)=>({
  meshes:s.sceneMeshes,curves:s.sceneCurves,canonicalBodies:[authority],canonicalDisplayIds:[exactId],
});

it("keeps one fixed certified reference byte-for-byte through mixed attach, edits, Undo and v9 reopen",async()=>{
  const {store,refs,ordinary,registry}=landExactOnFixedReference();
  const base=store.getSnapshot();
  const v6=deserializeTomo3DProject(serializeTomo3DProjectStrict({meshes:ordinary,cadLineReferences:refs}));
  const v8=deserializeTomo3DProject(serializeTomo3DProjectStrict({meshes:[exactCache()],canonicalBodies:[canonicalFixture],cadLineReferences:refs}));
  expect(v6).toMatchObject({ok:true,project:{schemaVersion:6,cadLineReferences:refs}});
  expect(v8).toMatchObject({ok:true,project:{schemaVersion:8,cadLineReferences:refs}});
  expect(base.cadLineReferences).toBe(refs);
  expect(refs[0].reference.placements.map(p=>p.affine)).toEqual(twoFloorCoordinates);
  const originalBytes=JSON.stringify(refs);
  const [first,sibling,exact]=base.sceneMeshes;
  const moved=transformMeshLocal(first,{mode:"translate",translate:[7,-4,2],scale:[1,1,1],rotateDeg:[0,0,0],pivot:[0,0,0]});
  expect(store.commit({sceneMeshes:[{...first,...moved},sibling,exact]},capture,untouched)).toBe(true);
  const afterOrd=store.getSnapshot();
  expect(afterOrd.sceneMeshes[0].positions).toEqual(movedFirstPositions);
  expect(afterOrd.sceneMeshes[1].positions).toEqual(secondPositions);
  expect(afterOrd.sceneMeshes[2]).toBe(exact);
  expect(afterOrd.cadLineReferences).toBe(refs);

  const movedExact=transformMeshLocal(exact,{mode:"translate",translate:[0,0,2],scale:[1,1,1],rotateDeg:[0,0,0],pivot:[0,0,0]});
  const authority={...canonicalFixture,placement:{origin:{x:40000,y:50000,z:2}}};
  const updated=registry.withReplaced(exactId,{...canonicalOwner(),archive:{version:"canonical",body:authority}});
  expect(store.commit({sceneMeshes:[...afterOrd.sceneMeshes.slice(0,2),{...exact,...movedExact}],exactRegistry:updated},
    capture,untouched)).toBe(true);
  const afterExact=store.getSnapshot();
  expect(afterExact.sceneMeshes[0].positions).toEqual(movedFirstPositions);
  expect(afterExact.sceneMeshes[1].positions).toEqual(secondPositions);
  expect(afterExact.cadLineReferences).toBe(refs);
  expect(store.undo(capture,untouched)).toBe(true);
  expect(store.getSnapshot()).toEqual(afterOrd);
  expect(store.getSnapshot().cadLineReferences).toBe(refs);
  expect(store.getSnapshot().sceneMeshes[2]).toBe(afterOrd.sceneMeshes[2]);
  expect(store.getSnapshot().exactRegistry).toBe(afterOrd.exactRegistry);
  expect(store.redo(capture,untouched)).toBe(true);
  expect(store.getSnapshot()).toEqual(afterExact);
  expect(store.getSnapshot().cadLineReferences).toBe(refs);
  expect(store.getSnapshot().sceneMeshes[2]).toBe(afterExact.sceneMeshes[2]);
  expect(store.getSnapshot().exactRegistry).toBe(afterExact.exactRegistry);

  const raw=serializeTomo3DProjectStrict({meshes:afterExact.sceneMeshes,curves:afterExact.sceneCurves,
    canonicalBodies:[authority],canonicalDisplayIds:[exactId],cadLineReferences:afterExact.cadLineReferences});
  const json=JSON.parse(raw);
  expect(JSON.stringify(json.cadLineReferences)).toBe(originalBytes);
  const downgraded={...json,schemaVersion:6};
  delete downgraded.canonicalBodies;
  delete downgraded.canonicalDisplayIds;
  expect(deserializeTomo3DProject(JSON.stringify(downgraded)).ok).toBe(false);
  expect(deserializeTomo3DProject(raw.replace('"cadLineReferences":','"cadLineReferences":[],"cadLineReferences":')).ok).toBe(false);
  expect(deserializeTomo3DProject(JSON.stringify({...json,cadLineReferences:[]})).ok).toBe(false);
  expect(()=>serializeTomo3DProjectStrict({...fileState(afterExact,authority),cadLineReferences:structuredClone(refs)})).toThrow(/certified/);
  const file=deserializeTomo3DProject(raw);
  if(!file.ok)throw Error(file.error);
  expect(file.project.schemaVersion).toBe(9);
  const read=vi.fn(async(_doc:unknown,_layer:string)=>({mesh:{...exactCache(),...movedExact},
    owner:{...canonicalOwner(),archive:{version:"canonical" as const,body:authority}}}));
  const restored=await restoreCanonicalDocument(file.project,read,()=>true);
  expect(read).toHaveBeenCalledTimes(1);
  const reopened=new DocumentStore<number>();
  expect(reopened.commit({sceneMeshes:restored.meshes,sceneCurves:file.project.curves,
    exactRegistry:restored.registry,cadLineReferences:file.project.cadLineReferences},capture,untouched,"replace")).toBe(true);
  const live=reopened.getSnapshot();
  expect(JSON.stringify(live.cadLineReferences)).toBe(originalBytes);
  expect(live.sceneMeshes.find(m=>m.id===ordinary[0].id)?.positions).toEqual(movedFirstPositions);
  expect(live.sceneMeshes.find(m=>m.id===ordinary[1].id)?.positions).toEqual(secondPositions);
  expect(live.exactRegistry?.projectBodies()).toMatchObject({canonicalBodies:[authority],canonicalDisplayIds:[exactId]});
});

