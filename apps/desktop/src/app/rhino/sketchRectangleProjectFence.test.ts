import {expect,it} from "vitest";
import {DocumentStore} from "../documentStore";
import {createSketchRectangleRegionStore} from "./sketchRectangleRegionStore";
import {createSketchRectangleDividerEditor} from "../sketchRectangleDividerEdit";
import {ExactDocumentRegistry} from "./exactDocument";
import {makeBox} from "../../core/geometry/meshBuilders";
import {makeRectangleSurface} from "../../core/geometry/rectangleSurface";
import {serializeOpenRhinoProjectStrict} from "../../core/projectIO";

it("never adopts a directory of exact geometry into the experimental rectangle domain",()=>{
  const store=new DocumentStore<number>(),capture=()=>0,discard=()=>{};
  const shellId="exact-shell",body={shellId,solid:{verifiedByKernel:true}};
  const registry=ExactDocumentRegistry.from([{archive:{version:1,unit:"m",body},shellId,volume:12,
    triangleFaceIds:Array(12).fill(shellId+"/face")}]);
  const mesh={...makeBox(4,3,1,{x:2,y:1.5,z:.5}),id:shellId};
  expect(store.commit({exactRegistry:registry,sceneMeshes:[mesh],sceneCurves:[]},capture,discard,"replace")).toBe(true);
  const original=store.getSnapshot(), project=(meshes:typeof original.sceneMeshes)=>({...registry.projectBodies(),meshes,curves:[]});
  let id=0;const host={store,editable:()=>true,allocateId:()=>`sandbox:${++id}`,project,capture,publish:discard};
  const corners=[{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0},{x:0,y:3,z:0}];
  const ordinary={...makeRectangleSurface(corners)!,id:"new-R"};
  const app=createSketchRectangleRegionStore({...host,enabled:()=>true});
  expect(app.mint(corners,ordinary)).toBe(false);
  const view={};const editor=createSketchRectangleDividerEditor({...host,viewLease:()=>view});
  expect(editor.captureRegion(mesh,0)).toBeUndefined();
  expect(editor.captureRim(mesh,{edgeId:"unknown",t:.5,point:[2,0,0]})).toBeUndefined();
  expect(store.getSnapshot()).toBe(original);expect(store.hasHistory).toBe(false);
  const saved=JSON.parse(serializeOpenRhinoProjectStrict(project(original.sceneMeshes)));
  expect(saved.schemaVersion).toBe(3);expect(saved.exactBodies).toEqual(registry.archives());
  expect(saved.sketchRectangleOwners).toBeUndefined();
});
