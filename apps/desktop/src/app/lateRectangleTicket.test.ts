import {preloadSketchRectangleProjectCodec} from "./sketchRectangleProjectCodec";
import {beforeAll,expect,it} from "vitest";
import {DocumentStore} from "./documentStore";
import {createSketchRectangleDividerEditor} from "./sketchRectangleDividerEdit";
import {makeRectangleSurface} from "../core/geometry/rectangleSurface";
import {deserializeSketchRectangleProject,serializeSketchRectangleProject} from "../core/sketchRectangleProject";
import type {TriMeshData} from "../types/blueprint";

const corners=[{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0},{x:0,y:3,z:0}];
const style={id:"authored",layer:"Default",name:"Rectangle Face",color:[9,18,27] as [number,number,number]};
const layers=[{name:"Default",color:style.color}];
const capture=()=>0,drop=()=>{};
function seed() {
  const store=new DocumentStore<number>();
  let id=0, view:object|undefined={}, writable=true, publications=0;
  const allocateId=()=>`ticket-${++id}`;
  const publish=()=>{publications++;};
  // Optional call preserves a valid ordinary face for the test-first red.
  const source:TriMeshData=store.createAuthoredRectangle?.(corners,style,allocateId,capture,publish) ??
    {...makeRectangleSurface(corners)!,...style};
  if(!store.getSnapshot().sceneMeshes.length)store.commit({sceneMeshes:[source]},capture,drop);
  const project=(meshes:TriMeshData[])=>({name:"Authored R",meshes,curves:store.getSnapshot().sceneCurves,layers});
  const editor=createSketchRectangleDividerEditor({store,viewLease:()=>view,editable:()=>writable,
    allocateId,project,capture,publish});
  const boundary=editor.authoredRim?.(source);
  const left={edgeId:boundary?.edgeIds[0]??"AB",point:[2,0,0] as [number,number,number],t:.5};
  const right={edgeId:boundary?.edgeIds[2]??"CD",point:[2,3,0] as [number,number,number],t:.5};
  return {store,source,editor,left,right,project,published:()=>publications,
    changeView:()=>{view={};},lock:()=>{writable=false;}};
}

it("late opt-in admits two certified opposite rims of this authored R and atomically saves two independently pullable regions",()=>{
  const s=seed(),{store,source,editor,left,right}=s;
  const before=store.getSnapshot(),initialPublications=s.published();
  expect(before.sketchRectangleOwners).toEqual([]);
  const a=editor.captureRim(source,left),b=editor.captureRim(source,right);
  expect(a).toBeDefined();expect(b).toBeDefined();
  expect(editor.splitAtClick(a!,b!)).toBe(true);
  const after=store.getSnapshot(),owner=after.sketchRectangleOwners[0]!,mesh=after.sceneMeshes[0]!;
  expect(after.sceneMeshes).toHaveLength(1);expect(after.sceneCurves).toEqual([]);
  expect(mesh.id).toBe(source.id);expect(mesh.color).toEqual(source.color);
  expect(s.published()).toBe(initialPublications+1);
  const wire=serializeSketchRectangleProject(s.project(after.sceneMeshes),after.sketchRectangleOwners);
  const reopened=deserializeSketchRectangleProject(wire);expect(reopened.ok).toBe(true);
  const first=editor.captureRegion(mesh,0)!,second=editor.captureRegion(mesh,2)!;
  expect(first.regionId).not.toBe(second.regionId);expect(owner.divider?.heights).toEqual([0,0]);
  expect(store.undo(capture,drop)).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual(before.sceneMeshes);
  expect(store.getSnapshot().sketchRectangleOwners).toEqual([]);
  expect(store.redo(capture,drop)).toBe(true);
  const owned=store.getSnapshot().sceneMeshes[0]!;
  const pull=editor.previewPull(editor.captureRegion(owned,0)!,.25)!;
  expect(editor.markRendered(pull)).toBe(true);expect(editor.confirm(pull)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners[0]!.divider?.heights).toEqual([.25,0]);
});

it("unissued/imported clone, another editor receipt, altered geometry, and stale CAS cannot change the ordinary scene",()=>{
  const s=seed(),{store,source,editor,left,right}=s;
  const issued=editor.captureRim(source,left);
  expect(issued).toBeDefined();
  expect(editor.captureRim({...source},left)).toBeUndefined();
  expect(editor.captureRim(source,{...left,point:[2,0,.1]})).toBeUndefined();
  const r=editor.captureRim(source,right)!;
  expect(editor.splitAtClick({...issued!},r)).toBe(false);
  const rival=seed();
  expect(editor.splitAtClick(rival.editor.captureRim(rival.source,rival.left)!,r)).toBe(false);
  store.checkpoint(capture);
  expect(editor.splitAtClick(issued!,r)).toBe(false);
  const x=editor.captureRim(source,left)!,y=editor.captureRim(source,right)!;
  s.changeView();expect(editor.splitAtClick(x,y)).toBe(false);
  source.positions[0]![2]=1;
  expect(editor.captureRim(source,left)).toBeUndefined();
  expect(store.getSnapshot().sketchRectangleOwners).toEqual([]);
});

it("Open clears authority even for identical mesh identity; a generic valid owner patch cannot bypass authoring",()=>{
  const s=seed(), {store,source,editor,left,right}=s;
  const rival=seed();
  const unissued=structuredClone(source);
  expect(store.commit({exactRegistry:null,sceneMeshes:[unissued],sceneCurves:[]},capture,drop,"replace")).toBe(true);
  expect(editor.authoredRim(unissued)).toBeUndefined();
  expect(editor.captureRim(unissued,left)).toBeUndefined();
  expect(store.commit({exactRegistry:null,sceneMeshes:[source],sceneCurves:[]},capture,drop,"replace")).toBe(true);
  expect(editor.authoredRim(source)).toBeUndefined();
  expect(editor.captureRim(source,right)).toBeUndefined();
  expect(rival.editor.splitAtClick(rival.editor.captureRim(rival.source,rival.left)!,rival.editor.captureRim(rival.source,rival.right)!)).toBe(true);
  const certified=rival.store.getSnapshot();
  expect(store.commit({sceneMeshes:certified.sceneMeshes,sketchRectangleOwners:certified.sketchRectangleOwners},capture,drop)).toBe(false);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(source);
  expect(store.getSnapshot().sketchRectangleOwners).toEqual([]);
});

beforeAll(async()=>{await preloadSketchRectangleProjectCodec();});
