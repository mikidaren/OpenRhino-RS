import {expect,it} from "vitest";
import {DocumentStore} from "./documentStore";
import {createSketchRectangleDividerEditor} from "./sketchRectangleDividerEdit";
import {buildSketchRectangleMesh,decodeSketchRectangleOwners} from "./sketchRectangleOwners";
import {deserializeSketchRectangleProject,serializeSketchRectangleProject} from "../core/sketchRectangleProject";
import type {RectangleDividerAnchor} from "../core/geometry/rectangleDivider";
import type {TriMeshData} from "../types/blueprint";

const corners=[[0,0,0],[4,0,0],[4,3,0],[0,3,0]];
const shape={meshId:"sheet",outer:{regionId:"base",boundary:{corners,edgeIds:["AB","BC","CD","DA"]}}};
const first:RectangleDividerAnchor={edgeId:"AB",t:.5,point:[2,0,0]}, second:RectangleDividerAnchor={edgeId:"CD",t:.5,point:[2,3,0]};
const style={name:"Plate",layer:"Walls",color:[200,50,50] as [number,number,number]};
const capture=()=>0, discard=()=>{};
const layers=[{name:"Walls",color:[200,50,50] as [number,number,number]}];
function seed() {
  const store=new DocumentStore<number>(), owners=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/1",owners:[shape]});
  store.commit({sceneMeshes:[buildSketchRectangleMesh(owners[0]!,style)],sketchRectangleOwners:owners},capture,discard);
  let view:object|undefined={},editable=true,allowSave=true,serial=0,published=0;
  const editor=createSketchRectangleDividerEditor({store,viewLease:()=>view,editable:()=>editable,allocateId:()=>"divider:"+(++serial),
    project:meshes=>({name:"V7 test",savedAt:"2026-12-15T00:00:00Z",meshes,curves:[],layers:allowSave?layers:[]}),
    capture,publish:()=>{published++;}});
  const mesh=()=>store.getSnapshot().sceneMeshes[0]!;
  const owner=()=>store.getSnapshot().sketchRectangleOwners[0]!;
  const split=()=>editor.previewSplit(editor.captureRim(mesh(),first)!,editor.captureRim(mesh(),second)!);
  const save=()=>serializeSketchRectangleProject({meshes:[mesh()],curves:[],layers},store.getSnapshot().sketchRectangleOwners);
  return {store,mesh,owner,editor,split,save,changeView:()=>{view={};},clip:()=>{view=undefined;},lock:()=>{editable=false;},
    refuseSave:()=>{allowSave=false;}, published:()=>published};
}
function confirm(s:ReturnType<typeof seed>, preview:NonNullable<ReturnType<ReturnType<typeof seed>["split"]>>) {
  expect(s.editor.markRendered(preview)).toBe(true);
  expect(s.editor.confirm(preview)).toBe(true);
}
const z=(mesh:TriMeshData,t:number)=>mesh.indices.slice(t*3,t*3+3).map(i=>mesh.positions[i]![2]);

it("binds split to exact native current rims and confirms one visible polygon receipt, never ordinary lookalikes",()=>{
  const s=seed(), rival=seed(), source=s.mesh();
  expect(s.editor.captureRim({...source},first)).toBeUndefined();
  expect(s.editor.captureRim(source,{...second,point:[2,3,1e-8]})).toBeUndefined();
  const a=s.editor.captureRim(source,first)!, b=s.editor.captureRim(source,second)!;
  expect(s.editor.previewSplit(a,rival.editor.captureRim(rival.mesh(),second)!)).toBeUndefined();
  const draft=s.editor.previewSplit(b,a)!; // Same canonical side IDs for reversed pencil direction.
  expect(s.editor.confirm(draft)).toBe(false); // Must first display the exact candidate.
  expect(s.editor.markRendered({...draft})).toBe(false);
  expect(Object.isFrozen(draft.mesh.positions[0])).toBe(true);
  confirm(s,draft);
  expect(s.editor.confirm(draft)).toBe(false);
  expect(s.editor.captureRim(s.mesh(),first)).toBeUndefined();
  expect(s.owner().divider?.anchors.map(a=>a.edgeId)).toEqual(["AB","CD"]);
  expect(s.mesh().layer).toBe("Walls");expect(s.mesh().color).toEqual(style.color);
  expect(s.published()).toBe(1);
});

it("P targets the picked surface only, after cold Open the sibling can move independently, each action has one Undo",()=>{
  const s=seed();confirm(s,s.split()!);const split=s.mesh(), baseId=s.owner().divider!.ids.newRegions;
  const east=s.editor.captureRegion(split,0)!;expect(east.regionId).toBe(baseId[0]);
  confirm(s,s.editor.previewPull(east,2)!);const lifted=s.mesh();
  expect(z(lifted,0)).toEqual([2,2,2]);expect(z(lifted,2)).toEqual([0,0,0]);
  const a=deserializeSketchRectangleProject(s.save());if(!a.ok)throw Error(a.error);
  const next=seed();expect(next.store.commit({exactRegistry:null,sceneMeshes:a.project.meshes,sceneCurves:a.project.curves,
    sketchRectangleOwners:a.owners},capture,discard,"replace")).toBe(true);
  expect(next.editor.captureRegion(next.mesh(),4)).toBeUndefined(); // Step wall is not one of the two working surfaces.
  const west=next.editor.captureRegion(next.mesh(),2)!;expect(west.regionId).toBe(baseId[1]);
  const before=next.mesh();confirm(next,next.editor.previewPull(west,-1)!);
  expect(z(next.mesh(),0)).toEqual([2,2,2]);expect(z(next.mesh(),2)).toEqual([-1,-1,-1]);
  expect(next.owner().divider!.ids.newRegions).toEqual(baseId);
  expect(next.store.undo(capture,discard)).toBe(true);expect(next.mesh()).toBe(before);
  expect(next.store.undo(capture,discard)).toBe(false);
  expect(next.store.redo(capture,discard)).toBe(true);
  expect(next.editor.captureRegion(next.mesh(),2)?.planePoint[2]).toBe(-1);
});

it("rejects escaped, superseded, hidden/clipped, history-only stale and unsaveable previews without writes",()=>{
  const s=seed();const baseline=s.store.getSnapshot();
  const a=s.split()!;const b=s.split()!;
  expect(s.editor.markRendered(a)).toBe(false);
  expect(s.editor.markRendered(b)).toBe(true);s.changeView();expect(s.editor.confirm(b)).toBe(false);
  const c=s.split()!;expect(s.editor.markRendered(c)).toBe(true);s.store.checkpoint(capture);
  expect(s.editor.confirm(c)).toBe(false);
  const d=s.split()!;expect(s.editor.markRendered(d)).toBe(true);s.editor.cancel();
  expect(s.editor.confirm(d)).toBe(false);
  const e=s.split()!;expect(s.editor.markRendered(e)).toBe(true);s.refuseSave();
  expect(s.editor.confirm(e)).toBe(false);
  const f=s.split()!;expect(s.editor.markRendered(f)).toBe(true);s.lock();
  expect(s.editor.confirm(f)).toBe(false);
  s.clip();expect(s.editor.captureRim(s.mesh(),first)).toBeUndefined();
  expect(s.store.getSnapshot()).toBe(baseline);expect(s.published()).toBe(0);
});

it("cuts a corner into a triangle and pentagon; pulls each without duplicating the tops or wall",()=>{
  const s=seed(), source=s.mesh();
  const a=s.editor.captureRim(source,first)!;
  const b=s.editor.captureRim(source,{edgeId:"BC",t:.5,point:[4,1.5,0]})!;
  expect(s.editor.splitAtClick(b,a)).toBe(true);
  const flat=s.mesh(), ids=s.owner().divider!.ids.newRegions;
  expect(flat.indices).toHaveLength(12);
  expect([0,1,2,3].map(i=>s.editor.captureRegion(flat,i)?.regionId)).toEqual([ids[0],ids[1],ids[1],ids[1]]);
  confirm(s,s.editor.previewPull(s.editor.captureRegion(flat,0)!,2)!);
  const one=s.mesh();
  expect(one.indices).toHaveLength(18);
  expect(z(one,0)).toEqual([2,2,2]);
  for(const t of [1,2,3])expect(z(one,t)).toEqual([0,0,0]);
  expect(s.editor.captureRegion(one,4)).toBeUndefined();
  confirm(s,s.editor.previewPull(s.editor.captureRegion(one,3)!,-1)!);
  expect(s.mesh().indices).toHaveLength(18);
  expect(z(s.mesh(),0)).toEqual([2,2,2]);
  for(const t of [1,2,3])expect(z(s.mesh(),t)).toEqual([-1,-1,-1]);
  const cold=deserializeSketchRectangleProject(s.save());if(!cold.ok)throw Error(cold.error);
  expect(cold.owners[0]?.divider).toEqual(s.owner().divider);
  expect(cold.project.meshes).toEqual([s.mesh()]);
  for(const previous of [one,flat,source]){
    expect(s.store.undo(capture,discard)).toBe(true);expect(s.mesh()).toBe(previous);
  }
});

it("rejects an unknown divider topology as a whole project, without dropping its owned face",()=>{
  const s=seed();confirm(s,s.split()!);
  const original=s.mesh(),archive=JSON.parse(s.save());
  const divider=archive.sketchRectangleOwners.owners[0].divider;
  divider.anchors.push({edgeId:"BC",t:.5,point:[4,1.5,0]});
  const opened=deserializeSketchRectangleProject(JSON.stringify(archive));
  expect(opened.ok).toBe(false);
  expect(opened).not.toHaveProperty("project");
  expect(s.mesh()).toBe(original);
});
