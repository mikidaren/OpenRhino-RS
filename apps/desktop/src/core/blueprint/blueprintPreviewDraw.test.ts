import { describe,expect,it,vi } from "vitest";
import type { EvaluationResult, TriMeshData } from "../../types/blueprint";
import { afterUsableBlueprintFrame,blueprintPreviewDrawReceipt,createBlueprintPreviewDrawSlot,stageBlueprintPreviewDraw } from "./blueprintPreviewDraw";
const sample=(id:string):TriMeshData=>({id,name:id,layer:"Default",color:[0,0,0],positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[],indices:[0,1,2],edges:[]});
const one=sample("candidate"),other=sample("unrelated");
const address={node:"move",port:"geometry"};
const result:EvaluationResult={meshes:[other,one],curves:[],diagnostics:[],timings:[],total_duration_ms:0,freecad_sync_requested:false,
  exactBlueprint:{complete:true,pins:[{...address,status:"ready"}],visuals:[{...address,entityId:one.id}]}};
describe("native Blueprint display receipt",()=>{
  it("only projects the intended native body and distinguishes a real draw",async()=>{
    const t=stageBlueprintPreviewDraw(result,address)!;expect(t.preview.meshes).toEqual([one]);expect(t.preview.meshes[0]).toBe(one);
    expect(blueprintPreviewDrawReceipt(t.preview)).toBe(t);expect(t.status).toBe("pending");
    const cancel=vi.fn();let after!:()=>void;t.mount(cb=>{after=cb;return cancel;});
    t.rendered();after();expect(await t.done).toBe("drawn");expect(cancel).toHaveBeenCalledTimes(1);
  });
  it("can settle an offscreen frame opportunity separately from a real draw",async()=>{
    const t=stageBlueprintPreviewDraw(result,address)!;let after!:()=>void;t.mount(cb=>{after=cb;return ()=>{};});
    after();expect(await t.done).toBe("opportunity");
  });
  it("an older gesture clearing after its commit cannot retire the next viewport ticket",async()=>{
    const publish=vi.fn();const slot=createBlueprintPreviewDrawSlot(publish),a={},b={};
    const old=slot.show(result,address,a);const first=publish.mock.calls[0]![0];
    const next=slot.show(result,address,b);const second=publish.mock.calls[1]![0];
    expect(await old).toBe(false);await slot.show(null,undefined,a);expect(publish).toHaveBeenCalledTimes(2);
    expect(blueprintPreviewDrawReceipt(first)).toBeUndefined();blueprintPreviewDrawReceipt(second)!.rendered();expect(await next).toBe(true);
    slot.clear(b);expect(publish).toHaveBeenLastCalledWith(null);
  });
  it("does not certify a lost GL context as a frame opportunity",async()=>{
    const t=stageBlueprintPreviewDraw(result,address)!;let lost=true,after!:()=>void;
    const canvas=new EventTarget(),renderer={domElement:canvas,getContext:()=>({isContextLost:()=>lost})};
    t.mount(finish=>afterUsableBlueprintFrame(cb=>{after=cb;return ()=>{};},()=>renderer,finish,()=>t.retire()));
    after();expect(t.status).toBe("pending");lost=false;canvas.dispatchEvent(new Event("webglcontextrestored"));
    after();expect(await t.done).toBe("opportunity");
  });
  it("retirement cannot authorize a stage and releases a waiting frame",async()=>{
    const t=stageBlueprintPreviewDraw(result,address)!;let after!:()=>void;t.mount(cb=>{after=cb;return ()=>{};});t.retire();after();t.rendered();
    expect(await t.done).toBe("retired");expect(blueprintPreviewDrawReceipt(t.preview)).toBeUndefined();
    expect(stageBlueprintPreviewDraw(result,{node:"wrong",port:"geometry"})).toBeUndefined();
  });
});
