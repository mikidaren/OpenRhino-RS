import {expect,it,vi} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {WORLD_TOP_CPLANE} from "../../../viewport/cplane";
import {createExactLineStartGateV2} from "../../exactLineAppToolV2";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";
import {beginCommandLineLease,dispatchCommandLine, type CommandLinePorts} from "../useCommandDispatch";

const fixture=({saveGuard=false,engineering=false}={})=>{
  const handlers=new Set<()=>void>();
  let phase:"pending"|"ready"|"quarantined"="pending",revision=8,published=7,layer:string|undefined;
  let beforeAck:Promise<void>|undefined, rejectY:number|undefined;
  const saves=new Map<string,()=>Promise<void>>();
  const events:string[]=[];
  const latch=()=>{let open!:()=>void;const wait=new Promise<void>(r=>{open=r;});return {wait,open};};
  const execute=vi.fn(async(_lease:unknown,_command:unknown)=>{
    if(phase!=="ready")return {kind:"rejected",code:"busy"};
    if(beforeAck){const wait=beforeAck;beforeAck=undefined;phase="pending";await wait;}
    if((_command as {start?:{y:number}}).start?.y===rejectY&&rejectY!==undefined){phase="ready";for(const fn of [...handlers])fn();return {kind:"rejected",code:"geometryRejected"};}
    events.push("line:"+(_command as {start:{y:number}}).start.y);
    revision=++published;phase="ready";for(const fn of [...handlers])fn();
    return {kind:"published",revision};
  });
  const state=()=>({phase,revision});
  const controller={state,execute,canSave:()=>phase==="ready",subscribeState:(fn:()=>void)=>{handlers.add(fn);return ()=>handlers.delete(fn);}};
  let owner={controller,engineering};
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
  const slot={current:{stopped:false}};
  const raw:CommandLinePorts={resetLine:lineStartGate.reset,finishEmpty:async()=>false,settings:()=>({aliases:{},zh:false,contourActive:false}),
    refuseSave:()=>saveGuard&&phase!=="ready",
    newDocument:async()=>{},resetPrimitive:()=>{},beginLine:()=>beginCommandLineLease(slot,()=>documentStore.session),batch:async()=>{},
    cancelPreviewTools:()=>{},repeat:()=>{},log,issue:async(input,macro,owns)=>{
      const save=saves.get(input);
      if(save){await save();return;}
      const command=parsed(input);
      if(command.spec.name==="Line")await runParsedCommandV2(ports,{...command,inMacro:macro},owns);
    }};
  return {reject(y:number){rejectY=y;},log,execute,lineStartGate,documentStore,exactPicks,cplaneRef,handlers,events,
    holdSave(text="Save File=before.tomo3d.json",{refused=false,manual=true,thrown=false,prime=true}={}){
      if(prime){phase="ready";revision=published;}
      const preflight=latch(),entered=latch(),transport=latch(),acknowledged=latch(),finish=latch();
      saves.set(text.split(";",1)[0]!,async()=>{
        await preflight.wait;
        const pinned=published;
        phase="pending";entered.open();
        await transport.wait;
        phase="ready";for(const fn of [...handlers])fn();
        acknowledged.open();
        await finish.wait;
        if(thrown)throw Error("file delivery failed");
        if(!refused&&phase==="ready"&&published===pinned)events.push("download:"+pinned);
      });
      const done=dispatchCommandLine(raw,text,manual);
      return {done,start:()=>{preflight.open();return entered.wait;},
        ack:()=>{transport.open();return acknowledged.wait;},finish:finish.open};
    },
    settle(value:"ready"|"quarantined"="ready",binding=8){phase=value;published=binding;for(const fn of [...handlers])fn();},
    queryPending(){revision=published;}, replaceOwner(){owner={controller,engineering};},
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


it.each([["Save File=before.tomo3d.json",true],["SaveAs File=before.tomo3d.json",false]] as const)(
  "waits for the raw %s through preflight, checkpoint ACK, validation and download",async(text,manual)=>{
    const f=fixture(),save=f.holdSave(text,{manual});
    const first=f.raw(1);
    expect(f.execute).not.toHaveBeenCalled();
    await save.start();
    const second=f.raw(2);
    expect(f.execute).not.toHaveBeenCalled();
    await save.ack();
    const third=f.raw(3);
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.events).toEqual([]);
    save.finish();await Promise.all([save.done,first,second,third]);
    expect(f.events).toEqual(["download:7","line:1","line:2","line:3"]);
    expect(f.execute.mock.calls.map(([lease])=>(lease as {revision:number}).revision)).toEqual([7,8,9]);
  });
it("lets a confirmed non-writing file failure finish before the next valid independent Line",async()=>{
  const f=fixture(),save=f.holdSave(undefined,{refused:true});
  await save.start();const line=f.raw(1);
  await save.ack();expect(f.execute).not.toHaveBeenCalled();
  save.finish();await Promise.all([save.done,line]);
  expect(f.events).toEqual(["line:1"]);
  expect(f.execute).toHaveBeenCalledOnce();
});
it.each(["Escape","document","owner","selection","quarantined"] as const)("does not replay a Line after Save across %s",async(reason)=>{
  const f=fixture(),save=f.holdSave();
  await save.start();const line=f.raw(1);
  await save.ack();
  if(reason==="Escape")f.lineStartGate.reset();
  if(reason==="document")f.documentStore.session={};
  if(reason==="owner")f.replaceOwner();
  if(reason==="selection")f.exactPicks.version++;
  if(reason==="quarantined")f.settle("quarantined",7);
  save.finish();await Promise.all([save.done,line]);
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.log).toHaveBeenCalledWith("info",expect.stringContaining("No geometry changed"));
});

it("keeps a raw file-delivery error observable while allowing the unchanged ready document to accept the Line",async()=>{
  const f=fixture(),save=f.holdSave(undefined,{thrown:true});
  const failed=expect(save.done).rejects.toThrow("file delivery failed");
  await save.start();const line=f.raw(1);
  await save.ack();expect(f.execute).not.toHaveBeenCalled();
  save.finish();await Promise.all([failed,line]);
  expect(f.events).toEqual(["line:1"]);
});
it("does not lose the first Save barrier when a second SaveAs finishes before it",async()=>{
  const f=fixture(),first=f.holdSave("Save File=before.tomo3d.json"),second=f.holdSave("SaveAs File=copy.tomo3d.json");
  const line=f.raw(1);
  await second.start();await second.ack();second.finish();await second.done;
  expect(f.events).toEqual(["download:7"]);expect(f.execute).not.toHaveBeenCalled();
  await first.start();await first.ack();first.finish();await Promise.all([first.done,line]);
  expect(f.events).toEqual(["download:7","download:7","line:1"]);
});
it("does not let a refused second SaveAs replace the first checkpoint barrier",async()=>{
  const f=fixture({saveGuard:true}),save=f.holdSave();
  await save.start();const line=f.raw(1);
  await f.holdSave("SaveAs File=refused.tomo3d.json",{prime:false}).done;
  await save.ack();expect(f.execute).not.toHaveBeenCalled();
  save.finish();await Promise.all([save.done,line]);
  expect(f.events).toEqual(["download:7","line:1"]);
});
it.each(["macro","managed library","engineering"] as const)("does not attach the ordinary project Save barrier to %s",async(kind)=>{
  const f=fixture({engineering:kind==="engineering"});
  const save=f.holdSave(kind==="macro"?"Save; Undo":kind==="managed library"?"SaveToLibrary":undefined);
  await save.start();
  await f.raw(1);
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.log).toHaveBeenCalledWith("error",expect.stringContaining("(busy)"));
  await save.ack();save.finish();await save.done;
  expect(f.events).toEqual(["download:7"]);
  expect(f.execute).toHaveBeenCalledOnce();
});

it("does not retry a refused first Line or lose its next valid sibling after Save",async()=>{
  const f=fixture(),save=f.holdSave();
  f.reject(1);await save.start();
  const first=f.raw(1),second=f.raw(2);
  await save.ack();expect(f.execute).not.toHaveBeenCalled();
  save.finish();await Promise.all([save.done,first,second]);
  expect(f.events).toEqual(["download:7","line:2"]);
  expect(f.execute.mock.calls.map(([lease,c])=>[(lease as {revision:number}).revision,(c as {start:{y:number}}).start.y])).toEqual([[7,1],[7,2]]);
});
