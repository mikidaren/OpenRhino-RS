import {describe,expect,it} from "vitest";
import {DocumentStore} from "./documentStore";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const capture=()=>null, noop=()=>{};
const empty={exactRegistry:null,sceneMeshes:[],sceneCurves:[]};
const view=(documentId:string,revision:number):KernelReadProjectionV2=>Object.freeze({
  documentId,revision,caches:Object.freeze([]),unavailable:Object.freeze([]),undoDepth:0,redoDepth:0,
});

describe("single exact document authority",()=>{
  it("refuses unheld or stale reads and keeps ownership after transport loss",()=>{
    const d=new DocumentStore(), b=d.bindKernelReadProjectionV2("v2")!;
    expect(d.bindKernelReadProjection("v1")).toBeUndefined();
    expect(b.accept(view("other",0),view("v2",0))).toBe(false);
    expect(b.accept(view("v2",0),view("v2",0))).toBe(true);
    expect(b.accept(view("v2",1),view("v2",1))).toBe(false);
    expect(b.holdAuthoring()).toBe(true);
    expect(d.commit(empty,capture,noop)).toBe(false);
    expect(b.accept(view("v2",1),view("v2",1))).toBe(true);
    const unchanged=d.getKernelReadProjectionV2();
    expect(b.accept(view("v2",1),view("v2",1))).toBe(true);
    expect(b.accept({...view("v2",1),undoDepth:1},view("v2",1))).toBe(false);
    expect(d.getKernelReadProjectionV2()).toBe(unchanged);
    b.dispose();
    b.releaseAuthoring();
    expect(d.getKernelReadProjectionV2()?.revision).toBe(1);
    expect(d.hasKernelHistoryAuthority()).toBe(true);
    expect(d.undo(capture,noop)).toBe(false);
    expect(d.bindKernelReadProjection("v1")).toBeUndefined();
  });
  it("cold adopts a detached committed read, and only its token claims the binding once",()=>{
    const d=new DocumentStore(), old=d.bindKernelReadProjection("v1")!;
    const committed=view("stage",4), token={};
    expect(d.replaceWithColdKernelV2(empty,capture,noop,committed,committed,token,()=>true)).toBe(true);
    expect(old.current()).toBe(false);
    expect(d.getKernelReadProjectionV2()).toBe(committed);
    expect(d.bindKernelReadProjectionV2("stage",{})).toBeUndefined();
    expect(d.bindKernelReadProjectionV2("stage",token)?.current()).toBe(true);
    expect(d.bindKernelReadProjectionV2("stage",token)).toBeUndefined();
  });
  it("preserves old ownership on cancellation, wrong lease, held authority or a throwing publish",()=>{
    const d=new DocumentStore(), old=d.bindKernelReadProjectionV2("previous")!;
    const prior=view("previous",0), next=view("stage",4), token={}, baseline=d.getSnapshot(), session=d.session;
    expect(old.accept(prior,prior)).toBe(true);
    expect(d.replaceWithColdKernelV2(empty,capture,noop,next,next,token,()=>false)).toBe(false);
    expect(d.replaceWithColdKernelV2(empty,capture,noop,next,prior,token,()=>true)).toBe(false);
    expect(old.holdAuthoring()).toBe(true);
    expect(d.replaceWithColdKernelV2(empty,capture,noop,next,next,token,()=>true)).toBe(false);
    old.releaseAuthoring();
    expect(()=>d.replaceWithColdKernelV2(empty,capture,()=>{throw Error("publish");},next,next,token,()=>true)).toThrow("publish");
    expect(d.getSnapshot()).toBe(baseline);
    expect(d.session).toBe(session);
    expect(old.current()).toBe(true);
    expect(d.getKernelReadProjectionV2()).toBe(prior);
  });
  it("refuses legacy history and parallel v2 editing bindings",()=>{
    const d=new DocumentStore();
    expect(d.commit(empty,capture,noop)).toBe(true);
    expect(d.bindKernelReadProjectionV2("new")).toBeUndefined();
    const pristine=new DocumentStore();
    expect(pristine.bindKernelReadProjectionV2("first")).toBeDefined();
    expect(pristine.bindKernelReadProjectionV2("other")).toBeUndefined();
  });
});
