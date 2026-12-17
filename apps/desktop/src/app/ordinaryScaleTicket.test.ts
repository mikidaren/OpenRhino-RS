import { describe,expect,it } from "vitest";
import { DocumentStore } from "./documentStore";
import { applyInteractivePoint,applyInteractiveTextInput,finishInteractiveSession,startInteractiveSession,updateInteractiveSelection } from "../rhino/interactive";
import type { CurveData,InteractiveSessionState } from "../types/blueprint";
import { createOrdinaryScaleGuard,type OrdinaryScaleState } from "./ordinaryScaleTicket";

const A:CurveData = {id:"a",name:"Old selection",kind:"Line",layer:"A",closed:false,points:[{x:2,y:0,z:0},{x:3,y:0,z:0}]};
const B:CurveData = {...A,id:"b",name:"New selection",layer:"B",points:[{x:10,y:1,z:0},{x:12,y:1,z:0}]};
const point=(session:InteractiveSessionState,p:[number,number,number])=>applyInteractivePoint(session,p,"Default",[]);
const text=(session:InteractiveSessionState,raw:string)=>applyInteractiveTextInput(session,raw,[0,0,0],"Default",[],"m");
const initial=()=>startInteractiveSession("Scale",{},["a"]);
const arm=(session:InteractiveSessionState,guard:ReturnType<typeof createOrdinaryScaleGuard>,world:ReturnType<typeof makeWorld>)=>{
  const pickup=point(session,[0,0,0]);
  expect(pickup.status).toBe("continue");
  expect(guard(session,pickup,world.read)).toBe(true);
  if (!pickup.session) throw new Error("no pivot");
  return pickup.session;
};
function makeWorld() {
  const store=new DocumentStore();const snap=store.getSnapshot;
  let selected=["a"],viewport=0,blocked=false,legacy=false;
  const capture=()=>snap();
  expect(store.commit({sceneCurves:[A,B]},capture,()=>{},"update")).toBe(true);
  return {store,snap,capture,pick(ids:string[]){selected=ids;},switchControls(){viewport++;},block(){blocked=true;},unsupported(){legacy=true;},
    read(ids:readonly string[]):OrdinaryScaleState {
      if (legacy) return {kind:"legacy"};
      if (blocked || ids.length!==selected.length || ids.some(id=>!selected.includes(id))) return {kind:"blocked"};
      return {kind:"ready",document:store.session,revision:store.revision,viewport,
        sources:snap().sceneCurves.flatMap(owner=>owner.id&&ids.includes(owner.id)?[{id:owner.id,owner}]:[])};
    }};
}

describe("ordinary Rhino Scale pivot authority",()=>{
  it("lets the native numeric factor, target length and picked reference routes land with an unchanged receipt",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard(),one=arm(initial(),guard,world);
    const factor=text(one,"2");expect(factor.transformAction?.scaleFactor).toBe(2);
    expect(guard(one,factor,world.read)).toBe(true);
    const second=point(one,[3,0,0]);expect(guard(one,second,world.read)).toBe(true);
    if (!second.session) throw new Error("missing first reference");
    const length=text(second.session,"6 m");expect(length.transformAction?.scaleFactor).toBe(2);
    expect(guard(second.session,length,world.read)).toBe(true);
    const picked=point(second.session,[6,0,0]);expect(picked.transformAction?.scaleFactor).toBe(2);
    expect(guard(second.session,picked,world.read)).toBe(true);
  });

  it("arms after actual post-select Enter, not selection or options, and refuses stale selection before the pivot",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard();
    const start=startInteractiveSession("Scale",{},[]);
    let called=0;
    const tender=(ids:readonly string[])=>{called++;return world.read(ids);};
    const chosen=updateInteractiveSelection(start,["a"]);
    const accepted=finishInteractiveSession(chosen,"Default");
    expect(guard(chosen,accepted,tender)).toBe(true);expect(called).toBe(0);
    if (!accepted.session) throw new Error("no post-select");
    expect(guard(accepted.session,text(accepted.session,"Copy=No"),tender)).toBe(true);expect(called).toBe(0);
    arm(accepted.session,guard,world);
    world.pick(["b"]);
    expect(guard(accepted.session,point(accepted.session,[0,0,0]),tender)).toBe(false);
    expect(called).toBe(1);
  });

  it("refuses later replaced raw selection without a Store revision, and refuses away/back with recorded revisions",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard(),one=arm(initial(),guard,world),candidate=text(one,"2");
    const revision=world.store.revision, marker=world.store.marker;
    world.pick(["b"]);expect(world.store.revision).toBe(revision);expect(guard(one,candidate,world.read)).toBe(false);
    expect(world.store.marker).toBe(marker);
    world.store.commit({selectedCurveIds:["b"]},world.capture,()=>{});world.pick(["b"]);
    world.store.commit({selectedCurveIds:["a"]},world.capture,()=>{});world.pick(["a"]);
    const m=world.store.marker;expect(guard(one,candidate,world.read)).toBe(false);
    expect(world.store.marker).toBe(m);
  });

  it("refuses after a real same-ID model Undo and leaves Redo intact",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard();
    const moved={...A,points:[{x:3,y:0,z:0},{x:4,y:0,z:0}]};
    expect(world.store.commit({sceneCurves:[moved,B]},world.capture,()=>{})).toBe(true);
    const st=arm(initial(),guard,world),pending=text(st,"2");
    expect(world.store.undo(world.capture,()=>{})).toBe(true);
    const before=world.snap(),marker=world.store.marker;
    expect(guard(st,pending,world.read)).toBe(false);
    expect(world.snap()).toBe(before);expect(world.store.marker).toBe(marker);
    expect(world.store.redo(world.capture,()=>{})).toBe(true);
    expect(world.snap().sceneCurves[0]).toEqual(moved);
  });

  it("refuses a replaced project even when the canonical IDs reappear",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard(),one=arm(initial(),guard,world),pending=text(one,"2");
    const old=world.store.session;
    expect(world.store.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[A,B]},world.capture,()=>{},"replace")).toBe(true);
    expect(world.store.session===old).toBe(false);expect(guard(one,pending,world.read)).toBe(false);
  });

  it("does not migrate a receipt to a replacement owner, lock or controls context",()=>{
    for (const change of ["owner","lock","controls"] as const) {
      const world=makeWorld(),guard=createOrdinaryScaleGuard(),one=arm(initial(),guard,world),pending=text(one,"2");
      if (change==="lock") world.block();
      if (change==="controls") world.switchControls();
      const read=(ids:readonly string[])=>{
        const live=world.read(ids);
        return change==="owner"&&live.kind==="ready"
          ? {...live,sources:live.sources.map(({id,owner})=>({id,owner:{...owner}}))} : live;
      };
      expect(guard(one,pending,read)).toBe(false);
    }
  });

  it("keeps its first receipt across clones and command-local Undo but not a new command",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard(),one=arm(initial(),guard,world);
    const undone=text(one,"Undo");expect(guard(one,undone,world.read)).toBe(true);
    if (!undone.session) throw new Error("missing live picker");
    expect(undone.session.pickedPoints.length).toBe(0);
    expect(guard(undone.session,point(undone.session,[1,0,0]),world.read)).toBe(true);
    world.switchControls();
    expect(guard(undone.session,point(undone.session,[1,0,0]),world.read)).toBe(false);
    arm(initial(),guard,world);
  });

  it("does not consume exact/legacy owner flows or the separate one-/two-dimensional commands",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard();
    world.unsupported();
    const one=arm(initial(),guard,world);expect(guard(one,text(one,"2"),world.read)).toBe(true);
    for (const kind of ["Scale1D","Scale2D"]) {
      const other=startInteractiveSession(kind,{},["a"]);
      expect(guard(other,point(other,[0,0,0]),()=>{throw new Error("unrelated command");})).toBe(true);
    }
    expect(guard(null,text(one,"2"),()=>{throw new Error("not interactive");})).toBe(true);
  });

  it("fails closed if a pending outcome targets another ID or duplicates target IDs",()=>{
    const world=makeWorld(),guard=createOrdinaryScaleGuard(),one=arm(initial(),guard,world),pending=text(one,"2");
    if (!pending.transformAction) throw new Error("missing scale action");
    for (const targetIds of [["b"],["a","a"],[]]) {
      expect(guard(one,{...pending,transformAction:{...pending.transformAction,targetIds}},world.read)).toBe(false);
    }
  });
});
