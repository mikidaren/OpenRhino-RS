import { expect, it } from "vitest";
import { readRetainedDxfAssets } from "./retainedDxfArchive";
import { DocumentStore } from "../app/documentStore";
import { deserializeOpenRhinoProject, serializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const data=()=>[{id:"dxfref-1",name:"Floors.dxf",reference:{
  schema:"tomo.dxf-line-reference/1",unit:"m",layers:[{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
  definitions:[{name:"Door",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,2,1],closed:false}],children:[]}],
  placements:[{sourceOrdinal:2,definition:0,layer:0,affine:[1,0,0,1,40000,50000,1,3.4]},
    {sourceOrdinal:7,definition:0,layer:0,affine:[-1,0,0,1,40020,50005,1,6.8]}],includeLayers:null,
}}];
const expired=()=>0, noop=()=>{};

it("saves original coordinates, immutable occurrence IDs, and ordinary authored curves only in an explicit v6 archive",()=>{
  const cadLineReferences=readRetainedDxfAssets(data());
  const ordinary={id:"Editable",kind:"Line" as const,points:[{x:0,y:0,z:0},{x:2,y:1,z:0}],closed:false,layer:"Default"};
  const json=serializeOpenRhinoProjectStrict({cadLineReferences,curves:[ordinary]});
  const raw=JSON.parse(json);
  expect(raw.schemaVersion).toBe(6);
  expect(raw.curves.map((c:{id:string})=>c.id)).toEqual(["Editable"]);
  const parsed=deserializeOpenRhinoProject(json);
  expect(parsed.ok).toBe(true);
  if (!parsed.ok) throw Error(parsed.error);
  expect(parsed.project.cadLineReferences).toEqual(cadLineReferences);
  expect(Object.isFrozen(parsed.project.cadLineReferences![0].reference.placements[0].affine)).toBe(true);
  expect(deserializeOpenRhinoProject(JSON.stringify({...raw,schemaVersion:2})).ok).toBe(false);
  expect(deserializeOpenRhinoProject(JSON.stringify({...raw,schemaVersion:"6"})).ok).toBe(false);
  expect(deserializeOpenRhinoProject(JSON.stringify({...raw,cadLineReferences:undefined})).ok).toBe(false);
  expect(deserializeOpenRhinoProject(json.replace('"sourceOrdinal": 2','"sourceOrdinal": 1, "sourceOrdinal": 2')).ok).toBe(false);
  expect(JSON.parse(serializeOpenRhinoProjectStrict({})).schemaVersion).toBe(2);
});
it("refuses invalid placement bindings, duplicates, non-finite geometry, unsupported range, and partial Save",()=>{
  const invalid=data();
  invalid[0].reference.placements[0].definition=1;
  expect(()=>readRetainedDxfAssets(invalid)).toThrow();
  expect(()=>readRetainedDxfAssets([...data(),...data()])).toThrow();
  const badGeometry=data();
  badGeometry[0].reference.definitions[0].strokes[0].xy[0]=Infinity;
  expect(()=>readRetainedDxfAssets(badGeometry)).toThrow();
  const distant=data();
  distant[0].reference.placements[1].affine[4]=80000;
  expect(()=>readRetainedDxfAssets(distant)).toThrow(/spatial rebasing/);
  expect(()=>serializeOpenRhinoProject({cadLineReferences:invalid as never})).toThrow();
});
it("shares the immutable asset through ordinary commits and undo; replace resets ownership",()=>{
  const store=new DocumentStore<number>();
  const assets=readRetainedDxfAssets(data());
  store.commit({cadLineReferences:assets},expired,noop);
  const imported=store.getSnapshot().cadLineReferences;
  expect(imported).toBe(assets);
  store.commit({sceneCurves:[]},expired,noop);
  expect(store.getSnapshot().cadLineReferences).toBe(imported);
  expect(store.undo(expired,noop)).toBe(true);
  expect(store.getSnapshot().cadLineReferences).toBe(imported);
  expect(store.undo(expired,noop)).toBe(true);
  expect(store.getSnapshot().cadLineReferences).toHaveLength(0);
  expect(store.redo(expired,noop)).toBe(true);
  expect(store.getSnapshot().cadLineReferences).toBe(imported);
  store.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},expired,noop,"replace");
  expect(store.getSnapshot().cadLineReferences).toHaveLength(0);
  expect(store.undo(expired,noop)).toBe(false);
});

it("freezes children even when an input wrapper was already frozen",()=>{
  const raw=data();
  Object.freeze(raw[0].reference);
  Object.freeze(raw[0]);
  Object.freeze(raw);
  const checked=readRetainedDxfAssets(raw);
  expect(Object.isFrozen(checked[0].reference.placements[0].affine)).toBe(true);
  expect(Object.isFrozen(checked[0].reference.definitions[0].strokes[0].xy)).toBe(true);
});
