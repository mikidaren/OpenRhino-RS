import { expect, it, vi } from "vitest";
import type { CurveData } from "../types/blueprint";
import { ExactDocumentRegistry } from "./rhino/exactDocument";
import { canonicalOwner, exactCache } from "./fixedReferenceMixed.fixture";
import { DocumentStore } from "./documentStore";

const line=(id:string):CurveData=>({id,name:id,layer:"L",kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]});
const ids=(s:Pick<DocumentStore<unknown>,"getSnapshot">)=>s.getSnapshot().sceneCurves.map(c=>c.id);
function fixture() {
  const store=new DocumentStore<string[]>();
  const registry=ExactDocumentRegistry.fromMixed([canonicalOwner()]);
  const base={exactRegistry:registry,sceneMeshes:[exactCache()],sceneCurves:[line("base")]};
  let selected=["base"];
  const capture=()=>[...selected], restore=(next:string[])=>{selected=next;};
  expect(store.commit(base,capture,()=>{},"replace")).toBe(true);
  return {store,base,capture,restore,selected:()=>selected,publish:(id:string)=>{selected=[id];}};
}

it.each([
  ["capture","record"],["publish","record"],["capture","replace"],["publish","replace"],
] as const)("rejects a nested %s callback's %s without changing callback ordering", (phase,mode)=>{
  const {store,base,capture,restore,selected,publish}=fixture(), old=store.getSnapshot();
  const initial={session:store.session,revision:store.revision,marker:store.marker};
  const calls:string[]=[];
  const append={sceneCurves:[...old.sceneCurves,line("outer")]};
  const innerCapture=vi.fn(capture), innerPublish=vi.fn();
  const tryNested=()=>{
    calls.push("nested");
    const patch=mode==="replace"
      ? {...base,sceneCurves:[line("replacement")]}
      : {sceneCurves:[...old.sceneCurves,line("nested")]};
    expect(store.commit(patch,innerCapture,innerPublish,mode)).toBe(false);
    expect(store.getSnapshot()).toBe(old);
  };
  const unsubscribe=store.subscribe(()=>{
    calls.push("notify");
    expect(ids(store)).toEqual(["base","outer"]);
    expect(selected()).toEqual(["outer"]);
    expect(store.revision).toBe(initial.revision+1);
  });
  expect(store.commit(append,()=>{
    calls.push("capture");
    expect(store.getSnapshot()).toBe(old);
    if(phase==="capture")tryNested();
    return capture();
  },next=>{
    calls.push("publish");
    expect(store.getSnapshot()).toBe(old); // Preserve the documented pre-install publisher order.
    expect(next.sceneCurves.map(c=>c.id)).toEqual(["base","outer"]);
    if(phase==="publish")tryNested();
    publish("outer");
  })).toBe(true);
  unsubscribe();
  expect(calls).toEqual(phase==="capture"?["capture","nested","publish","notify"]:["capture","publish","nested","notify"]);
  expect(innerCapture).not.toHaveBeenCalled();expect(innerPublish).not.toHaveBeenCalled();
  expect(store.session).toBe(initial.session);
  expect(store.revision).toBe(initial.revision+1);expect(store.marker).toBe(initial.marker+1);
  expect(store.getSnapshot().exactRegistry).toBe(old.exactRegistry);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(old.sceneMeshes[0]);
  expect(store.undo(capture,restore)).toBe(true);
  expect(ids(store)).toEqual(["base"]);expect(selected()).toEqual(["base"]);
  expect(store.undo(capture,restore)).toBe(false);
  expect(store.redo(capture,restore)).toBe(true);
  expect(ids(store)).toEqual(["base","outer"]);expect(selected()).toEqual(["outer"]);
  expect(store.redo(capture,restore)).toBe(false);
});

it("leaves earlier history intact when capture attempts nested checkpoint, clear, travel or legacy update",()=>{
  const {store,capture,restore}=fixture(), ignore=()=>{};
  expect(store.commit({sceneCurves:[line("earlier")]},capture,ignore)).toBe(true);
  const earlier=store.getSnapshot(), historyMark=store.marker, revision=store.revision;
  const nestedCapture=vi.fn(capture);
  expect(store.commit({sceneCurves:[line("latest")]},()=>{
    store.clear();
    store.checkpoint(nestedCapture);
    expect(store.undo(nestedCapture,restore)).toBe(false);
    expect(store.redo(nestedCapture,restore)).toBe(false);
    expect(store.updateLegacy({sceneCurves:[line("update")]},nestedCapture)).toBe(false);
    expect(store.getSnapshot()).toBe(earlier);
    expect(store.marker).toBe(historyMark);
    return capture();
  },ignore)).toBe(true);
  expect(nestedCapture).not.toHaveBeenCalled();
  expect(store.marker).toBe(historyMark+1);expect(store.revision).toBe(revision+1);
  expect(store.undo(capture,restore)).toBe(true);expect(ids(store)).toEqual(["earlier"]);
  expect(store.undo(capture,restore)).toBe(true);expect(ids(store)).toEqual(["base"]);
  expect(store.undo(capture,restore)).toBe(false);
});

it("blocks mutation during restore and notification, then allows a normal reopen with selection reset",()=>{
  const {store,base,capture,restore,selected,publish}=fixture();
  expect(store.commit({sceneCurves:[line("edited")]},capture,()=>publish("edited"))).toBe(true);
  const oldSession=store.session, prior=store.revision, nested=vi.fn(capture);
  let notices=0;
  const stop=store.subscribe(()=>{
    notices++;
    if(notices!==1)return;
    expect(ids(store)).toEqual(["base"]);expect(selected()).toEqual(["base"]);
    expect(store.revision).toBe(prior+1);
    expect(store.commit({sceneCurves:[line("reentrant")]},nested,()=>{})).toBe(false);
  });
  expect(store.undo(capture,next=>{
    expect(store.commit({...base,sceneCurves:[line("replacement")]},nested,()=>{},"replace")).toBe(false);
    restore(next);
  })).toBe(true);
  stop();
  expect(nested).not.toHaveBeenCalled();expect(notices).toBe(1);expect(store.session).toBe(oldSession);
  expect(store.commit({...base,sceneCurves:[line("reopened")]},capture,()=>publish("reopened"),"replace")).toBe(true);
  expect(store.session).not.toBe(oldSession);
  expect(ids(store)).toEqual(["reopened"]);expect(selected()).toEqual(["reopened"]);
  expect(store.undo(capture,restore)).toBe(false);
});

it("holds the fence through trusted authoring allocation and releases it after callback errors",()=>{
  const store=new DocumentStore<null>(), capture=()=>null;
  let n=0;
  const corners=[{x:0,y:0,z:0},{x:2,y:0,z:0},{x:2,y:2,z:0},{x:0,y:2,z:0}];
  const style={id:"authored",layer:"L",name:"Rectangle",color:[0,0,0] as [number,number,number]};
  const authored=store.createAuthoredRectangle(corners,style,()=>{
    expect(store.commit({sceneCurves:[line("allocator side effect")]},capture,()=>{})).toBe(false);
    return "local-"+n++;
  },capture,()=>{});
  expect(authored).toBeDefined();expect(store.authoredRectangle(authored!)).toBeDefined();
  expect(ids(store)).toEqual([]);
  const state=store.getSnapshot();
  expect(()=>store.commit({sceneCurves:[line("failed capture")]},()=>{throw Error("capture failure");},()=>{}))
    .toThrow("capture failure");
  expect(store.getSnapshot()).toBe(state);
  expect(store.commit({sceneCurves:[line("recovered")]},capture,()=>{})).toBe(true);
  expect(ids(store)).toEqual(["recovered"]);
});
