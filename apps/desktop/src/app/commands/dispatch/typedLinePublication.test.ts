import {expect,it,vi} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {WORLD_TOP_CPLANE} from "../../../viewport/cplane";
import {createExactLineStartGateV2} from "../../exactLineAppToolV2";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";
import {dispatchCommandLine, type CommandLinePorts} from "../useCommandDispatch";

const fixture=()=>{
  const handlers=new Set<()=>void>();
  let phase:"pending"|"ready"|"quarantined"="pending",revision=8,published=7,layer:string|undefined;
  let beforeAck:Promise<void>|undefined, rejectY:number|undefined;
  const execute=vi.fn(async(_lease:unknown,_command:unknown)=>{
    if(phase!=="ready")return {kind:"rejected",code:"busy"};
    if(beforeAck){const wait=beforeAck;beforeAck=undefined;phase="pending";await wait;}
    if((_command as {start?:{y:number}}).start?.y===rejectY&&rejectY!==undefined){phase="ready";for(const fn of [...handlers])fn();return {kind:"rejected",code:"geometryRejected"};}
    revision=++published;phase="ready";for(const fn of [...handlers])fn();
    return {kind:"published",revision};
  });
  const state=()=>({phase,revision});
  const controller={state,execute,canSave:()=>phase==="ready",subscribeState:(fn:()=>void)=>{handlers.add(fn);return ()=>handlers.delete(fn);}};
  let owner={controller};
  const lineStartGate=createExactLineStartGateV2(),log=vi.fn();
  const documentStore={session:{},revision:24,getKernelReadProjectionV2:()=>undefined};
  const exactPicks={version:0,get:()=>({})};
  const cplaneRef={current:WORLD_TOP_CPLANE,version:0};
  const ports={documentStore,log,exactPicks,cplaneRef,lineStartGate,interactiveSessionRef:{current:null},rhinoOptionsRef:{current:{units:"m"}},
    exactV2:{locked:()=>true,active:()=>owner,current:()=>({documentId:"exact",revision:published})},
    exactMove:{accepts:()=>false},exactAngle:{accepts:()=>false},exactEligible:()=>true,lineLayerReady:()=>true,projectNameRef:{current:"Test"},
    featurePicker:{cancel:vi.fn()},primitiveGate:{reset:vi.fn()},exactCurveEdit:{cancel:vi.fn()},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},
    captureLayerCreation:()=>({kind:"ready",authored:!!layer,...(layer?{surfaceOutput:{layer,objectId:"object"}}:{}),current:()=>true,
      wrap:(command:unknown)=>({kind:"ready",command})}),
    executeParsedBody:vi.fn(),
  } as unknown as RunParsedCommandV2Ports;
  const parsed=(text:string)=>resolveCommandInput(text,undefined,{authority:"exactV2"})!;
  const text=(y:number)=>`Line From=0,${y},0 To=1,${y},0`;
  const raw:CommandLinePorts={resetLine:lineStartGate.reset,finishEmpty:async()=>false,settings:()=>({aliases:{},zh:false,contourActive:false}),
    refuseSave:()=>false,newDocument:async()=>{},resetPrimitive:()=>{},beginLine:()=>({isCurrent:()=>true}),batch:async()=>{},
    cancelPreviewTools:()=>{},repeat:()=>{},log,issue:async(input,macro)=>{if(parsed(input).spec.name==="Line")await runParsedCommandV2(ports,{...parsed(input),inMacro:macro});}};
  return {reject(y:number){rejectY=y;},log,execute,lineStartGate,documentStore,exactPicks,cplaneRef,handlers,
    settle(value:"ready"|"quarantined"="ready",binding=8){phase=value;published=binding;for(const fn of [...handlers])fn();},
    queryPending(){revision=published;}, replaceOwner(){owner={controller};},
    holdFirst(){phase="ready";revision=published;let release!:()=>void;beforeAck=new Promise<void>(r=>{release=r;});return release;},
    setLayer(next:string){layer=next;},
    run(y=1,macro=false){return runParsedCommandV2(ports,{...parsed(text(y)),inMacro:macro});},
    raw:(y:number)=>dispatchCommandLine(raw,text(y),true),other:()=>dispatchCommandLine(raw,"Undo",true),
  };
};
it("waits after a native write acknowledgement, then uses the next published lease exactly once",async()=>{
  const f=fixture(),pending=f.run();
  expect(f.handlers.size).toBe(1);expect(f.execute).not.toHaveBeenCalled();
  f.settle();f.settle();await pending;
  expect(f.handlers.size).toBe(0);expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute).toHaveBeenCalledWith({documentId:"exact",revision:8},
    expect.objectContaining({type:"line",start:{x:0,y:1,z:0},end:{x:1,y:1,z:0}}));
});
it.each(["Escape","document","owner","layer","selection","CPlane","quarantine","unpublished"] as const)(
  "does not execute queued coordinates after %s",async(cause)=>{
    const f=fixture();f.setLayer("original");
    const pending=f.run();
    if(cause==="Escape")f.lineStartGate.reset();
    if(cause==="document")f.documentStore.session={};
    if(cause==="owner")f.replaceOwner();
    if(cause==="layer")f.setLayer("another");
    if(cause==="selection")f.exactPicks.version++;
    if(cause==="CPlane")f.cplaneRef.version++;
    f.settle(cause==="quarantine"?"quarantined":"ready",cause==="unpublished"?7:8);await pending;
    expect(f.execute).not.toHaveBeenCalled();expect(f.handlers.size).toBe(0);
    expect(f.log).toHaveBeenCalledWith("info",expect.stringContaining("No geometry changed"));
  },
);
it("retains second, third and fourth exact commands through native raw dispatch FIFO",async()=>{
  const f=fixture(),second=f.raw(2),third=f.raw(3),fourth=f.raw(4);
  expect(f.execute).not.toHaveBeenCalled();
  f.settle();await Promise.all([second,third,fourth]);
  expect(f.execute).toHaveBeenCalledTimes(3);
  expect(f.execute.mock.calls.map(([lease,command])=>[(lease as {revision:number}).revision,(command as {start:{y:number}}).start.y]))
    .toEqual([[8,2],[9,3],[10,4]]);
});
it("retains later complete Lines before the known first typed Line has acknowledged",async()=>{
  const f=fixture(),ack=f.holdFirst(),first=f.raw(1);
  expect(f.execute).toHaveBeenCalledOnce();
  const second=f.raw(2),third=f.raw(3);
  expect(f.execute).toHaveBeenCalledOnce();expect(f.handlers.size).toBe(1);
  ack();await Promise.all([first,second,third]);
  expect(f.execute.mock.calls.map(([lease,command])=>[(lease as {revision:number}).revision,(command as {start:{y:number}}).start.y]))
    .toEqual([[7,1],[8,2],[9,3]]);
});
it("revokes the whole waiting FIFO when the user issues an unrelated raw command",async()=>{
  const f=fixture(),second=f.raw(2),third=f.raw(3);
  await f.other();f.settle();await Promise.all([second,third]);
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.log.mock.calls.filter(([,msg])=>msg.includes("queued coordinates cancelled"))).toHaveLength(2);
});
it.each([false,true])("does not queue inside a macro (%s) or behind a read-only pending operation",async macro=>{
  const f=fixture();if(!macro)f.queryPending();
  await f.run(1,macro);
  expect(f.handlers.size).toBe(0);
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.log).toHaveBeenCalledWith("error",expect.stringContaining("(busy)"));
});

it("a confirmed no-write first Line does not lose its valid queued successor",async()=>{
  const f=fixture(),ack=f.holdFirst();f.reject(1);
  const first=f.raw(1),second=f.raw(2);
  ack();await Promise.all([first,second]);
  expect(f.execute.mock.calls.map(([lease,command])=>[(lease as {revision:number}).revision,(command as {start:{y:number}}).start.y])).toEqual([[7,1],[7,2]]);
});
it("a confirmed no-write queued Line does not lose the next valid Line",async()=>{
  const f=fixture(),ack=f.holdFirst();f.reject(2);
  const first=f.raw(1),second=f.raw(2),third=f.raw(3);
  ack();await Promise.all([first,second,third]);
  expect(f.execute.mock.calls.map(([lease,command])=>[(lease as {revision:number}).revision,(command as {start:{y:number}}).start.y])).toEqual([[7,1],[8,2],[8,3]]);
});
