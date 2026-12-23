import {describe,expect,it,vi} from "vitest";
import type {ExactPreviewLeaseV2,ExactPreviewOutcomeV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {
  createExactSolidPreviewToolV2,type ExactSolidTargetV2,
  type ExactSolidOperationV2,type ExactSolidPreviewCommandV2,
} from "./exactSolidPreviewToolV2";

function fixture(){
  let revision=7,documentId="solid-doc",binding={},generation=0,body="old";
  let selectionVersion=0,planeVersion=0;
  const cache={bodyId:"solid"} as KernelRenderCacheV2;
  const history:string[]=[];
  const lease=()=>({documentId,revision});
  const pending=(owner:string,bodyId:string)=>{
    const base=lease();
    return {kind:"preview" as const,revision,lease:{...base,owner,bodyId,generation:++generation},
      projection:{...base,caches:[cache],unavailable:[],undoDepth:0,redoDepth:0} as KernelReadProjectionV2};
  };
  const previewEdit=vi.fn(async(_l:ReturnType<typeof lease>,owner:string,bodyId:string,
      _c:unknown,_signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<KernelReadProjectionV2>>=>pending(owner,bodyId));
  const markPreviewRendered=vi.fn((_l:ReturnType<typeof lease>,_token:ExactPreviewLeaseV2)=>true);
  const commitPreview=vi.fn(async(_l:ReturnType<typeof lease>,_token:ExactPreviewLeaseV2):Promise<Exclude<ExactPreviewOutcomeV2<KernelReadProjectionV2>,{kind:"preview"}>>=>{
    history.push(body);body="edited";return {kind:"published" as const,revision:++revision};
  });
  const cancelPreview=vi.fn(async(_l:ReturnType<typeof lease>,_token:ExactPreviewLeaseV2)=>
    ({kind:"unchanged" as const,revision}));
  const controller={previewEdit,markPreviewRendered,commitPreview,cancelPreview};
  const m=new WeakMap<object,ExactSolidTargetV2>();
  const prepare=vi.fn((name:ExactSolidOperationV2,_raw:string,t:ExactSolidTargetV2):ExactSolidPreviewCommandV2|undefined=>{
    if(name==="FilletEdge"&&t.kind==="edge")
      return {type:"fillet_edge",target:{body:t.bodyId,edge:t.id},radius:0.02,new_face:"fillet"};
    if(name==="ChamferEdge"&&t.kind==="edge")
      return {type:"chamfer_edge",target:{body:t.bodyId,edge:t.id},distance:0.02,new_face:"chamfer"};
    if(name==="Shell"&&t.kind==="body")
      return {type:"shell_solid",body:t.bodyId,inward_thickness:0.02,boundary:{kind:"sealed",void_shell:"void"}};
    if(name==="Shell"&&t.kind==="face")
      return {type:"shell_solid",body:t.bodyId,inward_thickness:0.02,boundary:{kind:"open",opening_faces:t.ids}};
    if(name==="OffsetSolid"&&t.kind==="body")
      return {type:"offset_solid",body:t.bodyId,signed_distance:-0.02};
  });
  const tool=createExactSolidPreviewToolV2({
    current:()=>({controller,binding,lease:lease(),selectionVersion,planeVersion}),resolve:key=>m.get(key),prepare,
  });
  const mint=(kind:ExactSolidTargetV2["kind"]="edge")=>{
    const token=Object.freeze({bodyId:"solid",kind});
    const base={bodyId:"solid",lease:lease()} as const;
    m.set(token,kind==="edge"?{...base,kind,id:"edge-1"}:kind==="face"?{...base,kind,ids:["face-1"]}:{...base,kind});
    return token;
  };
  return {tool,mint,controller,prepare,pending,history,get body(){return body;},
    revoke:{revision:()=>{revision++;},binding:()=>{binding={};},document:()=>{documentId="another";},
      selection:()=>{selectionVersion++;},plane:()=>{planeVersion++;}},
    undo:()=>{const previous=history.pop();if(previous){body=previous;revision++;}return !!previous;}};
}

describe("exact solid gesture",()=>{
  it.each([
    ["FilletEdge","edge","fillet_edge"],["ChamferEdge","edge","chamfer_edge"],
    ["Shell","face","shell_solid"],["Shell","body","shell_solid"],["OffsetSolid","body","offset_solid"],
  ] as const)("%s with %s creates one rendered native lease and one undo frame in the host contract",async(name,kind,typed)=>{
    const f=fixture(),g=f.tool.arm(name,f.mint(kind),"gesture")!;
    const receipt=(await g.preview("given params"))!;
    expect(f.controller.previewEdit).toHaveBeenCalledWith({documentId:"solid-doc",revision:7},"gesture","solid",
      expect.objectContaining({type:typed}),expect.any(AbortSignal));
    expect(f.history).toEqual([]);
    expect(await g.confirm(receipt)).toBe(false); // paint is required
    expect(g.markRendered({...receipt})).toBe(false); // cache copy is not the rendered receipt
    expect(g.markRendered(receipt)).toBe(true);
    expect(await Promise.all([g.confirm(receipt),g.confirm(receipt)])).toEqual([true,false]);
    expect(f.controller.commitPreview).toHaveBeenCalledTimes(1);
    expect(f.controller.commitPreview.mock.calls[0][1]).toBe(f.controller.markPreviewRendered.mock.calls[0][1]);
    expect(f.body).toBe("edited");
    expect(f.undo()).toBe(true);
    expect(f.body).toBe("old");
    expect(f.undo()).toBe(false);
  });
  it("rejects cloned pick, wrong target kind and a prepared command aimed at another entity",async()=>{
    const f=fixture(),pick=f.mint();
    expect(f.tool.arm("FilletEdge",{...pick},"gesture")).toBeUndefined();
    expect(f.tool.arm("Shell",pick,"gesture")).toBeUndefined();
    const g=f.tool.arm("FilletEdge",pick,"gesture")!;
    f.prepare.mockReturnValueOnce({type:"fillet_edge",target:{body:"other",edge:"edge-1"},radius:1,new_face:"n"});
    expect(await g.preview("valid-looking input")).toBeUndefined();
    expect(f.controller.previewEdit).not.toHaveBeenCalled();
  });
  it.each(["revision","binding","document","selection","plane"] as const)("cleans stale preview on %s change without committing",async key=>{
    const f=fixture(),g=f.tool.arm("ChamferEdge",f.mint(),"old")!;
    const receipt=(await g.preview("Distance=.02"))!;
    expect(g.markRendered(receipt)).toBe(true);
    f.revoke[key]();
    expect(await g.confirm(receipt)).toBe(false);
    await vi.waitFor(()=>expect(f.controller.cancelPreview).toHaveBeenCalledTimes(1));
    expect(f.controller.commitPreview).not.toHaveBeenCalled();
    expect(f.history).toEqual([]);
    expect(f.body).toBe("old");
  });
  it("cancels a late native lease after Escape and cannot commit it",async()=>{
    const f=fixture();
    let release!:()=>void;
    f.controller.previewEdit.mockImplementationOnce(async(_l,owner,id)=>{
      await new Promise<void>(r=>{release=r;});
      return f.pending(owner,id);
    });
    const g=f.tool.arm("FilletEdge",f.mint(),"pending")!;
    const waiting=g.preview("Radius=.02");
    await vi.waitFor(()=>expect(f.controller.previewEdit).toHaveBeenCalledTimes(1));
    g.cancel();
    expect(f.controller.previewEdit.mock.calls[0][4]?.aborted).toBe(true);
    release();
    expect(await waiting).toBeUndefined();
    expect(f.controller.cancelPreview).toHaveBeenCalledTimes(1);
    expect(f.controller.commitPreview).not.toHaveBeenCalled();
  });
  it("serializes switching operations and only paints the latest receipt per gesture",async()=>{
    const f=fixture(),old=f.tool.arm("FilletEdge",f.mint(),"first")!;
    const stale=(await old.preview("Radius=.02"))!;
    const next=f.tool.arm("OffsetSolid",f.mint("body"),"second")!;
    const first=(await next.preview("Distance=.02"))!;
    expect(f.controller.cancelPreview).toHaveBeenCalledTimes(1);
    expect(old.closed).toBe(true);
    expect(old.markRendered(stale)).toBe(false);
    const second=(await next.preview("Distance=.03"))!;
    expect(next.markRendered(first)).toBe(false);
    expect(await next.confirm(first)).toBe(false);
    expect(next.markRendered(second)).toBe(true);
    expect(await next.confirm(second)).toBe(true);
    expect(f.controller.commitPreview).toHaveBeenCalledTimes(1);
    expect(f.history).toHaveLength(1);
  });
});

it("reports only the current definitive solid refusal and clears it on the next request without permitting a write",async()=>{
  const f=fixture(),g=f.tool.arm("Shell",f.mint("body"),"gesture")!;
  f.controller.previewEdit.mockResolvedValueOnce({kind:"rejected",code:"invalidParameter",message:"Thickness exceeds limit"});
  expect(await g.preview("Thickness=100")).toBeUndefined();
  expect(g.refusal).toEqual({code:"invalidParameter",message:"Thickness exceeds limit"});
  expect(f.controller.commitPreview).not.toHaveBeenCalled();
  const good=await g.preview("Thickness=.02");expect(good).toBeDefined();expect(g.refusal).toBeUndefined();
});
it("does not expose a definitive error for a cancelled or superseded native request",async()=>{
  const f=fixture(),g=f.tool.arm("Shell",f.mint("body"),"gesture")!;let reject!:(v:ExactPreviewOutcomeV2<KernelReadProjectionV2>)=>void;
  f.controller.previewEdit.mockImplementationOnce(()=>new Promise(r=>{reject=r;}));
  const old=g.preview("Thickness=100");await vi.waitFor(()=>expect(f.controller.previewEdit).toHaveBeenCalledTimes(1));
  const next=g.preview("Thickness=.02");reject({kind:"rejected",code:"invalidParameter",message:"obsolete detail"});
  expect(await old).toBeUndefined();expect(await next).toBeDefined();expect(g.refusal).toBeUndefined();expect(f.controller.commitPreview).not.toHaveBeenCalled();
});

it("keeps a known commit refusal and retires painted lease without retrying",async()=>{
  const f=fixture(),g=f.tool.arm("Shell",f.mint("body"),"gesture")!,receipt=(await g.preview("Thickness=.02"))!;
  expect(g.markRendered(receipt)).toBe(true);
  f.controller.commitPreview.mockResolvedValueOnce({kind:"rejected",code:"invalidParameter",message:"Changed geometry is not writable"});
  expect(await g.confirm(receipt)).toBe(false);expect(g.refusal).toEqual({code:"invalidParameter",message:"Changed geometry is not writable"});
  expect(await g.confirm(receipt)).toBe(false);expect(f.controller.commitPreview).toHaveBeenCalledTimes(1);
  expect(f.controller.cancelPreview).toHaveBeenCalledTimes(1);expect(f.history).toEqual([]);
});
