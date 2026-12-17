import {expect,it} from "vitest";
import {DocumentStore} from "./documentStore";
import type {CanonicalReply} from "../api/canonicalKernel";
import type {Vec3} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {createSketchRectangleCPlaneRef} from "./rhino/sketchRectanglePlaneBirth";
import {planSketchRectangleExactPull} from "./rhino/sketchRectangleExactPullScaffold";
import witness from "./rhino/sketchRectangleExactPullWitness.json";

const [x0,x1,y0,y1]=[1.0156880073683823,5.0171280156867155,.015688933341138522,3.017127714868593] as const;
const corners:Vec3[]=[{x:x0,y:y0,z:0},{x:x1,y:y0,z:0},{x:x1,y:y1,z:0},{x:x0,y:y1,z:0}];
const capture=()=>null, silent=()=>{};
const nativeReply=witness as unknown as Extract<CanonicalReply,{ok:true}>;

function fixture(exact=true){
  const store=new DocumentStore<null>(), tracker=createSketchRectangleCPlaneRef(WORLD_TOP_CPLANE);
  const provenance=exact?tracker.begin(store.session,WORLD_TOP_CPLANE):undefined;
  let seq=0;
  const source=store.createAuthoredRectangle(corners,{id:"source",name:"Rectangle Face",layer:"Default",color:[190,190,190]},()=>("rect"+seq++),capture,silent,provenance)!;
  const birth=tracker.read();
  const pick={};
  const read=(mesh=store.getSnapshot().sceneMeshes[0]!)=>({scene:store.getSnapshot(),session:store.session,revision:store.revision,marker:store.marker,
    ticket:store.authoredRectangle(mesh),plane:birth,pick,normal:[0,0,1] as const,hasAuthoringExtras:false,writable:true});
  const arm=()=>{const r=read();return planSketchRectangleExactPull(r,birth,r.scene.sceneMeshes[0]!,"su_exact",.75)!;};
  return {store,source,read,arm,provenance};
}

it("rehydrates only a captured live ticket on a cloned Undo frame and can repeat exact P",()=>{
  const f=fixture(),first=f.store.authoredRectangle(f.source)!;
  expect(first.birth).toBe(f.provenance);
  expect(first.birth?.session).toBe(f.store.session);
  const run=()=>{const plan=f.arm(),shot=plan.accept(f.read(),nativeReply)!;
    expect(plan.markRendered(f.read(),shot)).toBe(true);
    expect(f.store.commit(plan.confirm(f.read(),shot)!,capture,silent)).toBe(true);
    expect(f.store.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual(["su_exact"]);
  };
  run();
  expect(f.store.undo(capture,silent)).toBe(true);
  const [flat]=f.store.getSnapshot().sceneMeshes;
  expect(flat).not.toBe(f.source);
  expect(flat).toEqual(f.source);
  expect(f.store.authoredRectangle(flat!)?.source).toBe(flat);
  expect(f.store.authoredRectangle(flat!)?.owner).toBe(first.owner);
  expect(f.store.authoredRectangle(flat!)?.session).toBe(first.session);
  expect(f.store.authoredRectangle(flat!)?.birth).toBe(f.provenance);
  expect(f.store.authoredRectangle(f.source)).toBeUndefined();
  run(); // a second exact P against the restored rectangle needs no remint from triangles
  expect(f.store.undo(capture,silent)).toBe(true);
  expect(f.store.redo(capture,silent)).toBe(true);
  expect(f.store.getSnapshot().exactRegistry?.size).toBe(1);
  expect(f.store.undo(capture,silent)).toBe(true);
  expect(f.read().ticket?.owner).toBe(first.owner);
});

it("Esc after Undo invalidates an in-flight or painted pull without an empty Undo entry",()=>{
  const f=fixture();
  const p=f.arm(),r=p.accept(f.read(),nativeReply)!;
  expect(p.markRendered(f.read(),r)).toBe(true);
  expect(f.store.commit(p.confirm(f.read(),r)!,capture,silent)).toBe(true);
  expect(f.store.undo(capture,silent)).toBe(true);
  const before=f.read();
  const newPlan=f.arm();
  const newReceipt=newPlan.accept(f.read(),nativeReply)!;
  expect(newPlan.markRendered(f.read(),newReceipt)).toBe(true);
  newPlan.cancel();
  expect(newPlan.accept(f.read(),nativeReply)).toBeUndefined();
  expect(newPlan.confirm(f.read(),newReceipt)).toBeUndefined();
  expect(f.read()).toEqual(before);
  expect(f.store.undo(capture,silent)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
});

it("never grants authority to an identical same-ID replacement, even when Redo restores it",()=>{
  const f=fixture(),clone=structuredClone(f.source);
  expect(f.store.commit({sceneMeshes:[clone]},capture,silent)).toBe(true);
  expect(f.store.authoredRectangle(clone)).toBeUndefined();
  expect(f.store.undo(capture,silent)).toBe(true);
  expect(f.read().ticket).toBeDefined(); // authentic prior frame, not just equal geometry
  expect(f.store.redo(capture,silent)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([clone]);
  expect(f.read().ticket).toBeUndefined();
});

it("Open/replace, same object in another session, and cold reopen never mint a ticket",()=>{
  const f=fixture(),session=f.store.session;
  const saved=JSON.parse(JSON.stringify(f.source));
  expect(f.store.commit({exactRegistry:null,sceneMeshes:[f.source],sceneCurves:[]},capture,silent,"replace")).toBe(true);
  expect(f.store.session).not.toBe(session);
  expect(f.store.authoredRectangle(f.source)).toBeUndefined();
  expect(f.store.undo(capture,silent)).toBe(false);
  const other=new DocumentStore<null>();
  expect(other.commit({exactRegistry:null,sceneMeshes:[saved],sceneCurves:[]},capture,silent,"replace")).toBe(true);
  expect(other.authoredRectangle(saved)).toBeUndefined();
  expect(other.commit({sceneMeshes:[f.source]},capture,silent)).toBe(true);
  expect(other.authoredRectangle(f.source)).toBeUndefined();
  expect(other.undo(capture,silent)).toBe(true);
  expect(other.authoredRectangle(other.getSnapshot().sceneMeshes[0]!)).toBeUndefined();
});

it("ordinary drawing without exact birth keeps Main's post-Undo authority behavior",()=>{
  const f=fixture(false);
  expect(f.store.authoredRectangle(f.source)).toBeDefined();
  expect(f.store.authoredRectangle(f.source)?.birth).toBeUndefined();
  expect(f.store.commit({sceneMeshes:[]},capture,silent)).toBe(true);
  expect(f.store.undo(capture,silent)).toBe(true);
  const [restored]=f.store.getSnapshot().sceneMeshes;
  expect(restored).not.toBe(f.source);
  expect(restored).toEqual(f.source);
  expect(f.store.authoredRectangle(restored!)).toBeUndefined();
});
