import {expect,it,vi} from "vitest";
import {startExactPointCommandV2} from "./exactPointCommandV2";
import {exactPointDefinitionV2} from "./exactPointCatalogV2";
import {WORLD_FRONT_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState} from "../types/blueprint";
const flush=async()=>{for(let i=0;i<30;i++)await Promise.resolve();};
function fixture(authored=true){
  let session:InteractiveSessionState|null=null;
  const lease={documentId:"doc",revision:4};
  const peekM2=vi.fn(async(_lease:unknown,_cmd:unknown)=>({kind:"projection",projection:{caches:[{bodyId:"body"}]}}));
  const peekLayerBody=vi.fn(peekM2.getMockImplementation()!);
  const peekCreationDraft=vi.fn(async(_lease:unknown,_cmd:unknown,_signal?:AbortSignal)=>({kind:"projection",projection:{caches:[{bodyId:"body"}]}}));
  const execute=vi.fn(async(_lease:unknown,_cmd:unknown)=>({kind:"published"}));
  const owner={controller:{peekM2,peekLayerBody,peekCreationDraft,execute}};
  const wrap=(geometry:Readonly<Record<string,unknown>>)=>({kind:"ready" as const,command:authored?{type:"document_edit",edit:{geometry}}:geometry});
  const paintNativePreview=vi.fn<(ghost:unknown)=>void>();
  const operation={active:()=>owner,current:()=>lease};
  startExactPointCommandV2(exactPointDefinitionV2("Cylinder")!,{
    name:"Cylinder",raw:"",context:{id:"body",plane:WORLD_FRONT_CPLANE,units:"m"},
    operation:operation as never,eligible:()=>true,current:()=>true,session:()=>session,setSession:s=>{session=s;},
    creation:{kind:"ready",authored,current:()=>true,wrap},log:vi.fn(),paintNativePreview,
  });
  return {peekM2,peekLayerBody,peekCreationDraft,execute,paintNativePreview,session:()=>session!,cancel(){session?.exactDocumentCancel?.();session=null;}};
}
it.each([true,false])("round solid hover uses native peek (authored=%s), then exactly one write",async authored=>{
  const f=fixture(authored);
  f.session().exactCurveConstruction!.point([1,2,3]);
  f.session().exactCurveConstruction!.text("2m");
  const t=f.session().exactCurveConstruction!;
  t.hover!([1,-2,3]);await flush();
  const peek=f.peekCreationDraft;
  expect(f.peekLayerBody).not.toHaveBeenCalled();expect(f.peekM2).not.toHaveBeenCalled();
  expect(peek).toHaveBeenCalledOnce();
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.paintNativePreview).toHaveBeenLastCalledWith(expect.objectContaining({bodies:[{bodyId:"body"}]}));
  t.point([1,-2,3]);await flush();
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute.mock.calls[0]).toEqual(peek.mock.calls[0]?.slice(0,2));
});
it("never commits or paints after Escape retires a pending ghost",async()=>{
  const f=fixture();
  let release!:()=>void;
  f.peekCreationDraft.mockImplementationOnce(()=>new Promise(resolve=>{release=()=>resolve({kind:"projection",projection:{caches:[{bodyId:"body"}]}}); }));
  f.session().exactCurveConstruction!.point([1,2,3]);f.session().exactCurveConstruction!.text("2m");
  f.session().exactCurveConstruction!.hover!([1,-2,3]);await flush();
  f.cancel();release();await flush();
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.paintNativePreview.mock.calls.every(([g])=>g===undefined)).toBe(true);
});
it("a verified native refusal keeps the gesture usable for a corrected preview",async()=>{
  const f=fixture();
  f.execute.mockResolvedValueOnce({kind:"rejected"});
  f.session().exactCurveConstruction!.point([1,2,3]);f.session().exactCurveConstruction!.text("2m");
  const t=f.session().exactCurveConstruction!;
  t.hover!([1,-2,3]);await flush();t.point([1,-2,3]);await flush();
  expect(f.session()).toBeTruthy();
  t.hover!([1,-3,3]);await flush();
  expect(f.peekCreationDraft).toHaveBeenCalledTimes(2);
  t.point([1,-3,3]);await flush();
  expect(f.execute).toHaveBeenCalledTimes(2);expect(f.session()).toBeNull();
});

it("final click is not queued behind a still-pending native creation read",async()=>{
  const f=fixture();let release!:()=>void;
  f.peekCreationDraft.mockImplementationOnce(()=>new Promise(resolve=>{release=()=>resolve({kind:"projection",projection:{caches:[{bodyId:"body"}]}});}));
  f.session().exactCurveConstruction!.point([1,2,3]);f.session().exactCurveConstruction!.text("2m");
  const t=f.session().exactCurveConstruction!;t.hover!([1,-2,3]);await flush();
  t.point([1,-2,3]);await flush();expect(f.execute).toHaveBeenCalledOnce();
  expect(f.peekCreationDraft.mock.calls[0]?.[2]?.aborted).toBe(true);
  release();await flush();expect(f.paintNativePreview.mock.calls.every(([g])=>g===undefined)).toBe(true);
});
