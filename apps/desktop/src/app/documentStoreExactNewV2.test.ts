import {describe,expect,it,vi} from "vitest";
import {DocumentStore} from "./documentStore";
import {EMPTY_GRAPH} from "./constants";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const blank={exactRegistry:null,sceneMeshes:[],sceneCurves:[],graph:EMPTY_GRAPH};
const view:KernelReadProjectionV2={documentId:"model",revision:1,caches:[],unavailable:[],undoDepth:1,redoDepth:0};
function fixture(){
  const d=new DocumentStore(), binding=d.bindKernelReadProjectionV2("model")!;
  expect(binding.holdAuthoring()).toBe(true);
  expect(binding.accept(view,view)).toBe(true);
  binding.releaseAuthoring();
  return {d,binding,original:d.session};
}
describe("confirmed New for exact v2",()=>{
  it("retires exactly the confirmed revision, before notifying subscribers about the blank document",()=>{
    const {d,binding,original}=fixture(),publish=vi.fn();
    const observe=vi.fn(()=>[d.session!==original,binding.current(),d.getKernelReadProjectionV2()]);
    d.subscribe(observe);
    expect(d.commit(blank,()=>null,publish,"replace")).toBe(false); // unrestricted legacy Open stays closed
    expect(d.replaceWithBlankAfterExactV2(blank,()=>null,publish,view,()=>true)).toBe(true);
    expect(publish).toHaveBeenCalledOnce();
    expect(observe.mock.results.map(r=>r.value)).toEqual([[true,false,undefined]]);
    expect(d.hasHistory).toBe(false);
    expect(d.undo(()=>null,()=>{})).toBe(false);
    expect(binding.accept(view,view)).toBe(false);
  });
  it("preserves the original binding if consent expires, the owner is busy, the input isn't blank, or publish throws",()=>{
    const {d,binding,original}=fixture(),publish=vi.fn();
    const attempt=(patch:Parameters<typeof d.replaceWithBlankAfterExactV2>[0],guard=()=>true,expected=view)=>
      d.replaceWithBlankAfterExactV2(patch,()=>null,publish,expected,guard);
    expect(attempt(blank,()=>false)).toBe(false);
    let n=0;
    expect(attempt(blank,()=>++n===1)).toBe(false);
    expect(attempt(blank,()=>true,{...view})).toBe(false);
    expect(binding.holdAuthoring()).toBe(true);
    expect(attempt(blank)).toBe(false);
    binding.releaseAuthoring();
    expect(attempt({...blank,hiddenMeshIds:["old"]})).toBe(false);
    expect(attempt({...blank,graph:{...EMPTY_GRAPH,name:"file"}})).toBe(false);
    expect(publish).not.toHaveBeenCalled();
    expect(()=>d.replaceWithBlankAfterExactV2(blank,()=>null,()=>{throw Error("publish");},view,()=>true)).toThrow("publish");
    expect(d.session).toBe(original);
    expect(binding.current()).toBe(true);
    expect(d.getKernelReadProjectionV2()).toBe(view);
  });
});
