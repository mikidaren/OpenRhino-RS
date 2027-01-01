import {expect,it,vi} from "vitest";
import {createOrientedBoxToolV2} from "./useOrientedBoxV2";
import {copyBoxPlane} from "../rhino/orientedBoxGesture";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE,type CPlanePt} from "../viewport/cplane";
import type {InteractiveSessionState,CameraPreset} from "../types/blueprint";
import {viewportInteractionGeneration} from "../rhino/interactionPreference";
const flush=async()=>{for(let i=0;i<16;i++)await Promise.resolve();};
function fixture(capture:boolean|"default"=false,raw= WORLD_FRONT_CPLANE,cold?:()=>Promise<void>){
  let preset:CameraPreset="perspective";
  let layerEpoch=0;
  let session:InteractiveSessionState|null=null,revision=1,version=1,valid=true,model=true,
    plane=copyBoxPlane(raw),hoverPoint:CPlanePt=[0,0,0];
  const execute=vi.fn(async()=>({kind:"published"})),peekM2=vi.fn(async()=>({kind:"projection",projection:{caches:[]}}));
  const peekLayerBox=vi.fn(async()=>({kind:"projection",projection:{caches:[]}}));
  const peekBoxDraft=vi.fn(async(_lease:unknown,_cmd:unknown,_signal?:AbortSignal)=>({kind:"projection",projection:{caches:[]}}));
  const owner={controller:{canSave:()=>true,execute,peekM2,peekLayerBox,peekBoxDraft}};
  let opened=!cold;
  const operation={active:()=>opened?owner:undefined,current:()=>opened?({documentId:"box-doc",revision}):undefined,
    ensure:vi.fn(async()=>{await cold?.();opened=true;return owner;})};
  const report=vi.fn(),paint=vi.fn(),committed=vi.fn();
  const type=()=>session;
  const ports=()=>({
    operation:operation as unknown as ReturnType<Parameters<typeof createOrientedBoxToolV2>[0]>["operation"],
    eligible:()=>!!cold,readSession:type,setSession:(s:InteractiveSessionState|null)=>{session=s;},
    readPlane:()=>plane,readPlaneVersion:()=>version,readUnits:()=>"m" as const,readPreset:()=>preset,single:()=>true,
    modelAllowed:()=>model,canStart:()=>true,hoverPoint,paint,id:()=>"stable-box",report,committed,
  });
  const tool=createOrientedBoxToolV2(ports);
  const authored=capture===true;
  const wrap=(command:Readonly<Record<string,unknown>>)=>({kind:"ready" as const,command:authored
    ?{type:"document_edit",edit:{kind:"create_on_layer",edit:{object_id:"object-id",layer:"layer-id",geometry:command}}}
    :command});
  const creation=capture?{kind:"ready" as const,authored,current:()=>layerEpoch===0,wrap}:undefined;
  return {tool,execute,peekM2,peekLayerBox,peekBoxDraft,wrap,report,paint,committed,operation,owner,get session(){return session;},
    start(){tool.start({plane,rawPlane:plane,units:"m",valid:()=>valid&&(creation?.current()??true),creation});},
    pane(next:CameraPreset){preset=next;tool.reconcile();},
    text(v:string){session!.exactDocumentText!(v);},
    point(p:CPlanePt){const s=session!;s.exactDocumentPoint!(p,{session:s,frame:s.viewportPointFrame!,generation:viewportInteractionGeneration()});},
    hover(p:CPlanePt){hoverPoint=p;tool.reconcile();},
    revoke:{layer:()=>{layerEpoch+=2;},revision:()=>revision++,version:()=>version++,plane:()=>{plane.origin[0]++;},document:()=>valid=false,clipping:()=>model=false,escape:()=>tool.cancel()},
  };
}
it("uses a pinned actual owner, mouse point brands, local dimensions and one native atomic Box submit",async()=>{
  const f=fixture();f.start();await flush();
  const s=f.session!;s.exactDocumentPoint!([1,2,3]);expect(f.session?.stepIndex).toBe(0);
  f.point([1,2,3]);expect(f.session?.stepIndex).toBe(1);
  f.point([3,2.0000002,6]);expect(f.session?.stepIndex).toBe(2);
  expect(f.session?.pickConstraint).toEqual({kind:"surface-distance",basePoint:[3,2,6],axis:[0,-1,0]});
  f.hover([3,-2,6]);await flush();expect(f.peekBoxDraft).toHaveBeenCalledTimes(1);
  f.text("-400cm");f.text("4m");await flush();
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith({documentId:"box-doc",revision:1},
    {type:"box",id:"stable-box",width:2,depth:3,height:4,placement:{origin:{x:1,y:6,z:3},
      x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}}});
  expect(f.committed).toHaveBeenCalledTimes(1);expect(f.session).toBeNull();
});
it.each(["revision","version","plane","document","clipping","escape"] as const)("never writes after %s authority changes",async key=>{
  const f=fixture();f.start();f.text("1,2,3");f.text("2m 3m");await flush();
  const old=f.session!;f.revoke[key]();old.exactDocumentText!("4m");f.tool.reconcile();await flush();
  expect(f.execute).not.toHaveBeenCalled();expect(f.session).toBeNull();
});
it("does not label a rotated ordinary Box as an integer-mm certificate",async()=>{
  const f=fixture();f.start();await flush();f.text("1,2,3");f.text("2000mm 3000mm");
  expect(f.session?.stepIndex).toBe(2);expect(f.execute).not.toHaveBeenCalled();
  f.text("4000mm");await flush();expect(f.execute).toHaveBeenCalledWith(expect.anything(),expect.objectContaining({type:"box",height:4}));
});

it("clears native ghost on zero-height invalid hover, but explicit numeric confirmation remains valid",async()=>{
  const f=fixture();f.start();f.text("1,2,3");f.text("2m 3m");await flush();
  f.hover([3,-2,6]);await flush();expect(f.peekBoxDraft).toHaveBeenCalledTimes(1);
  expect(f.paint).toHaveBeenLastCalledWith(expect.objectContaining({lease:{documentId:"box-doc",revision:1}}));
  f.hover([3,2,6]);await flush();expect(f.paint).toHaveBeenLastCalledWith(undefined);
  expect(f.execute).not.toHaveBeenCalled();
  f.text("4m");await flush();expect(f.execute).toHaveBeenCalledTimes(1);
});

it("peeks the bare native Box returned by an unbound Default-layer capture",async()=>{
  const f=fixture("default");f.start();await flush();
  f.point([-2,0,-1]);f.point([2,0,2]);f.hover([2,-3,2]);await flush();
  expect(f.peekLayerBox).not.toHaveBeenCalled();
  expect(f.peekBoxDraft).toHaveBeenCalledOnce();
  expect(f.peekBoxDraft).toHaveBeenCalledWith({documentId:"box-doc",revision:1},expect.objectContaining({
    type:"box",id:"stable-box",width:4,depth:3,height:3,
  }),expect.any(AbortSignal));
  expect(f.paint).toHaveBeenLastCalledWith(expect.objectContaining({lease:{documentId:"box-doc",revision:1}}));
  expect(f.execute).not.toHaveBeenCalled();
  f.point([2,-3,2]);await flush();
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute.mock.calls[0]).toEqual(f.peekBoxDraft.mock.calls[0].slice(0,2));
});

it("uses the same authored object and body for native hover and confirmed write; a retired layer intent cannot be reused",async()=>{
  const f=fixture(true);f.start();await flush();f.point([1,2,3]);f.text("2m 3m");f.hover([3,-2,6]);await flush();
  expect(f.peekBoxDraft).toHaveBeenCalledOnce();expect(f.peekLayerBox).not.toHaveBeenCalled();expect(f.peekM2).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  f.point([3,-2,6]);await flush();expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute.mock.calls[0]).toEqual(f.peekBoxDraft.mock.calls[0].slice(0,2));
  expect(f.execute).toHaveBeenCalledWith({documentId:"box-doc",revision:1},expect.objectContaining({type:"document_edit"}));
  const g=fixture(true);g.start();await flush();g.point([1,2,3]);g.text("2m 3m");g.revoke.layer();g.point([3,-2,6]);g.tool.reconcile();await flush();
  expect(g.execute).not.toHaveBeenCalled();expect(g.session).toBe(null);
});

it("rebases a typed first corner to the current default pane, then holds it across subsequent view changes",async()=>{
  const f=fixture(false,WORLD_TOP_CPLANE);
  f.start();await flush();
  f.pane("front");f.text("2m,3m");
  expect(f.session?.pickedPoints).toEqual([[2,0,3]]);
  f.pane("right");f.text("4m,5m");f.text("2m");await flush();
  expect(f.execute).toHaveBeenCalledWith(expect.anything(),expect.objectContaining({
    width:4,depth:5,height:2,placement:{origin:{x:2,y:0,z:3},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}},
  }));
});
it("never changes an explicitly authored CPlane when typing from a different pane",async()=>{
  const f=fixture(false,WORLD_FRONT_CPLANE);
  f.start();await flush();f.pane("top");f.text("2m,3m");
  expect(f.session?.pickedPoints).toEqual([[2,0,3]]);
});

it("supports single-number length -> width (or Enter for square) -> height on oriented Box",async()=>{
  const f=fixture(false,WORLD_FRONT_CPLANE);
  f.start();await flush();f.text("1,2,3");f.text("2m");
  expect(f.session?.stepIndex).toBe(1);
  expect(f.session?.prompt).toContain("Width of base");
  expect(f.session?.canFinishWithEnter).toBe(true);
  f.text("u");
  expect(f.session?.pickedPoints).toEqual([[1,2,3]]);
  expect(f.session?.prompt).toBe("Other corner of base or local width depth:");
  f.text("2m");
  f.text(""); // Enter for square base (2m x 2m)
  expect(f.session?.stepIndex).toBe(2);
  f.text("4m");await flush();
  expect(f.execute).toHaveBeenCalledWith(expect.anything(),expect.objectContaining({
    type:"box",width:2,depth:2,height:4,
  }));
});

it("keeps a cold final Box point, shows slow progress, and Escape before native dispatch prevents the edit",async()=>{
  vi.useFakeTimers();
  try{
    let release!:()=>void;const gate=new Promise<void>(r=>release=r);
    const f=fixture(false,WORLD_FRONT_CPLANE,()=>gate);
    f.start();f.text("1,2,3");f.text("2m 3m");f.text("4m");await flush();
    expect(f.execute).not.toHaveBeenCalled();
    vi.advanceTimersByTime(200);
    expect(f.report).toHaveBeenCalledWith("info","Box: Creating exact geometry; please wait.");
    f.session!.exactDocumentCancel!();expect(f.session).toBeNull();
    release();await flush();expect(f.execute).not.toHaveBeenCalled();
    f.start();f.text("1,2,3");f.text("2m 3m");f.text("4m");await flush();
    expect(f.execute).toHaveBeenCalledTimes(1);expect(f.committed).toHaveBeenCalledTimes(1);
  }finally{vi.useRealTimers();}
});
