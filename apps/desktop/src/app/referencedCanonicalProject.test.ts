import { describe, expect, it, vi } from "vitest";
import { readRetainedDxfAssets } from "../cad/retainedDxfArchive";
import { makeBox } from "../core/geometry/meshBuilders";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import type { CanonicalBody } from "../api/canonicalKernel";
import { DocumentStore } from "./documentStore";
import { createOpenGate, readOpenFile } from "./projectOpen";
import { ExactDocumentRegistry } from "./rhino/exactDocument";

const references = () => readRetainedDxfAssets([{
  id: "dxfref-floor", name: "Floor.dxf", reference: {
    schema: "tomo.dxf-line-reference/1", unit: "m", includeLayers: null,
    layers: [{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
    definitions: [{name:"Grid",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,4,1],closed:false}],children:[]}],
    placements: [
      {sourceOrdinal:2,definition:0,layer:0,affine:[1,0,0,1,40000,50000,1,3.4]},
      {sourceOrdinal:7,definition:0,layer:0,affine:[-1,0,0,1,40020,50005,1,6.8]},
    ],
  },
}]);
const id = "wall";
const mesh = (height = 3) => ({...makeBox(4,.25,height,{x:40002,y:50000,z:height/2}),id,layer:"Default"});
// Identity-only fixture. The WASM/native smoke suite certifies Rust graphs.
const graph = {format:"tomo.brep/1",shell:{id},placement:{origin:{x:40000,y:50000,z:0}}} as CanonicalBody;
const canonical = {meshes:[mesh()],canonicalBodies:[graph]};
const scope = () => ({...canonical,cadLineReferences:references()});
const owner = (height = 3) => ({
  shellId:id, archive:{version:"canonical" as const,body:graph},volume:height,triangleFaceIds:Array(12).fill(id+"/face/z+"),
});
const capture = () => 0;
const noop = () => {};

describe("read-only references in a canonical document", () => {
  it("uses a distinct numeric envelope for both authorities; v5 and v6 still round-trip", async () => {
    for (const [state,version] of [[canonical,5],[{cadLineReferences:references()},6],[scope(),8]] as const) {
      const text = serializeTomo3DProjectStrict(state);
      expect(JSON.parse(text).app).toBe("TOMO3D");
      if (version!==8) {
        const old = {...JSON.parse(text),app:"OpenRhino-RS"};
        expect(deserializeTomo3DProject(JSON.stringify(old))).toMatchObject({ok:true,project:{app:"TOMO3D"}});
      }
      const result = deserializeTomo3DProject(text);
      if (!result.ok) throw Error(result.error);
      expect(result.project.schemaVersion).toBe(version);
      expect(result.project.canonicalBodies).toEqual("canonicalBodies" in state ? state.canonicalBodies : undefined);
      expect(result.project.cadLineReferences).toEqual("cadLineReferences" in state ? state.cadLineReferences : undefined);
      const again = deserializeTomo3DProject(serializeTomo3DProjectStrict(result.project));
      expect(again).toEqual(result);
      if (version===8) {
        const open = createOpenGate(() => ({session:{},revision:0,graph:{}}));
        const routed = await readOpenFile(open(),{name:"floor.openrhino.json",text:async()=>text},true);
        expect(routed).toMatchObject({kind:"project",payload:{kind:"legacy",project:{schemaVersion:8}}});
      }
    }
  });

  it("rejects incomplete, forged, legacy, mistagged and duplicate-key combinations",async()=>{
    const value = JSON.parse(serializeTomo3DProjectStrict(scope()));
    for (const invalid of [
      {...value,schemaVersion:undefined},{...value,schemaVersion:5},{...value,schemaVersion:6},{...value,schemaVersion:"8"},
      {...value,app:"OpenRhino-RS"},{...value,app:undefined},
      {...value,canonicalBodies:[]},{...value,cadLineReferences:[]},{...value,exactBodies:[]},
      {...value,canonicalBodies:undefined},{...value,cadLineReferences:undefined},
      {...value,canonicalBodies:[{...graph,shell:{id:"other"}}]},
      {...value,cadLineReferences:[{...value.cadLineReferences[0],id:"forged-id"}]},
      {...value,curves:[{id:"curve",kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]}]},
      {...value,meshes:[...value.meshes,{...value.meshes[0],id:"foreign"}]},
    ]) expect(deserializeTomo3DProject(JSON.stringify(invalid)).ok).toBe(false);
    const raw = JSON.stringify(value);
    expect(deserializeTomo3DProject(raw.replace('"format":','"format":"tomo.brep/1","format":')).ok).toBe(false);
    expect(deserializeTomo3DProject(raw.replace('"name":"Floor.dxf"','"name":"Dropped.dxf","name":"Floor.dxf"')).ok).toBe(false);
    expect(deserializeTomo3DProject(raw.replace('"schemaVersion":8','"schemaVersion":5,"schemaVersion":8')).ok).toBe(false);
    expect(()=>serializeTomo3DProjectStrict({...scope(),cadLineReferences:[]} as never)).toThrow();
    expect(()=>serializeTomo3DProjectStrict({...scope(),exactBodies:[]})).toThrow();
    const open=createOpenGate(()=>({session:{},revision:0,graph:{}}));
    const renamed={name:"floor.json",text:async()=>raw.replace('"schemaVersion":8','"schemaVersion":6')};
    expect(await readOpenFile(open(),renamed,true)).toMatchObject({kind:"error"});
  });

  it("commits and restores one scene; keeps the exact cache and read-only asset separate",()=>{
    const store=new DocumentStore<number>(), cadLineReferences=references();
    const registry=ExactDocumentRegistry.from([owner()]);
    store.commit({cadLineReferences},capture,noop);
    const before=store.getSnapshot(), changed=vi.fn();
    store.subscribe(changed);
    expect(store.commit({sceneMeshes:[mesh()],sceneCurves:[],exactRegistry:registry},capture,noop)).toBe(true);
    const exact=store.getSnapshot();
    expect(exact.cadLineReferences).toBe(before.cadLineReferences);
    const rev=store.revision;
    expect(store.commit({sceneMeshes:[mesh(4)],exactRegistry:registry.withReplaced(id,owner(4))},capture,noop)).toBe(true);
    expect(store.revision).toBe(rev+1);
    expect(store.getSnapshot().cadLineReferences).toBe(cadLineReferences);
    expect(store.undo(capture,noop)).toBe(true);
    expect(store.getSnapshot()).toBe(exact);
    expect(store.redo(capture,noop)).toBe(true);
    const after=store.getSnapshot(), revision=store.revision;
    const publish=vi.fn();
    expect(store.commit({cadLineReferences:references()},capture,publish)).toBe(false);
    expect(()=>store.commit({exactRegistry:registry,sceneMeshes:[mesh(),mesh()],sceneCurves:[],cadLineReferences},capture,publish,"replace")).toThrow();
    const legacy=ExactDocumentRegistry.from([{...owner(),archive:{version:1,unit:"m",body:{shellId:id,solid:{}}}}]);
    expect(()=>store.commit({exactRegistry:legacy,sceneMeshes:[mesh()],sceneCurves:[],cadLineReferences},capture,publish,"replace")).toThrow();
    const forged=Object.freeze([{...cadLineReferences[0],id:"forged"}]) as unknown as typeof cadLineReferences;
    expect(()=>store.commit({exactRegistry:registry,sceneMeshes:[mesh()],sceneCurves:[],cadLineReferences:forged},capture,publish,"replace")).toThrow();
    expect(store.getSnapshot()).toBe(after);
    expect(store.revision).toBe(revision);
    expect(publish).not.toHaveBeenCalled();
    expect(changed).toHaveBeenCalledTimes(4);
  });
});
