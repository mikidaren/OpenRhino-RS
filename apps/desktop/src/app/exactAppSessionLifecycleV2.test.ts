import {describe,expect,it,vi} from "vitest";
import {DocumentStore} from "./documentStore";
import {createKernelSessionV2Client} from "../api/kernelSessionV2";
import {createExactLineStartGateV2} from "./exactLineAppToolV2";
import {createExactAppSessionV2,exactFrameFromCPlaneV2,runExactAppPrimitiveV2} from "./exactAppSessionV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";

function fixture(beforeOpen?:()=>Promise<void>, beforeWarmup?:()=>Promise<void>){
  // The store identity changes on New. Use real projection bindings and the
  // real authoring controller; only the asynchronous Rust transport is faked.
  let store=new DocumentStore("m");
  const clients:{dispose:ReturnType<typeof vi.fn>;calls:string[]}[]=[];
  const operation=createExactAppSessionV2({
    get session(){return store.session;},
    getKernelReadProjectionV2:()=>store.getKernelReadProjectionV2(),
    bindKernelReadProjectionV2:(id,adoption)=>store.bindKernelReadProjectionV2(id,adoption),
  },false,()=>{
    let disposed=false,revision=0;
    const calls:string[]=[],dispose=vi.fn(()=>{disposed=true;});
    clients.push({dispose,calls});
    return {dispose,warmup:async()=>{await beforeWarmup?.();},async send(input){
      if(disposed)return {kind:"transportError",code:"kernelUnavailable",uncertain:false} as const;
      const {op,documentId}=JSON.parse(input);calls.push(op);
      if(op==="open")await beforeOpen?.();
      const base=revision;
      if(op==="execute")revision++;
      const result=op==="read"?{op,undoDepth:revision,redoDepth:0,views:[]}:
        op==="execute"?{op,reply:{revision,base_revision:base}}:{op};
      return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision,result})};
    }};
  },()=>`doc-${clients.length}`);
  type Ports=Parameters<typeof runExactAppPrimitiveV2>[0];
  const report=vi.fn(),arm=vi.fn<Ports["arm"]>();
  function box(raw="",current=()=>true){
    const id=store.session;
    return runExactAppPrimitiveV2({name:"Box",raw,units:"m",plane:WORLD_TOP_CPLANE,argsOnly:false,pickAllowed:true,
      canStart:()=>true,valid:()=>store.session===id&&current(),eligible:()=>true,operation,id:()=>"box",arm,report});
  }
  const replace=()=>{
    const expected=store.getKernelReadProjectionV2()!;
    expect(store.replaceWithBlankAfterExactV2({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},
      ()=>null,()=>{},expected,()=>operation.active()?.controller.canSave()===true)).toBe(true);
    operation.dropStale();
  };
  return {operation,clients,box,arm,report,replace,switchWhileOpening(){store=new DocumentStore("m");operation.dropStale();}};
}
const pick={intent:{kind:"Box",anchor:"bottomCenter",width:1,depth:2,height:3},
  frame:exactFrameFromCPlaneV2(WORLD_TOP_CPLANE)} as const;

describe("exact primitive worker ownership",()=>{
  it("never hands a retired document's warmed client to the next Box",async()=>{
    const f=fixture();
    await f.operation.warmup();
    await f.box("Width=1 Depth=2 Height=3");
    expect(f.clients).toHaveLength(1);
    expect(f.operation.current()?.revision).toBe(1);
    f.replace();
    await f.box("Width=1 Depth=2 Height=3");
    expect(f.clients).toHaveLength(2);
    expect(f.clients[0].dispose).toHaveBeenCalledOnce();
    expect(f.clients[0].calls).toEqual(["open","read","execute","read","close"]);
    expect(f.clients[1].calls).toEqual(["open","read","execute","read"]);
    expect(f.report.mock.calls).toEqual([["published"],["published"]]);
  });
  it("keeps sequential warmup failures outside the document and opens only on a fresh ready worker",async()=>{
    const store=new DocumentStore("m"), post:string[]=[];
    let failWarmup=true,workers=0;
    const terminated=vi.fn();
    const operation=createExactAppSessionV2(store,false,()=>createKernelSessionV2Client({
      native:false,
      makeWorker(){
        workers++;
        const worker={
          onmessage:null as ((event:{data:unknown})=>void)|null,
          postMessage(data:{kind?:string;id?:number;input?:string}){
            const request=data.input?JSON.parse(data.input):undefined;
            post.push(data.kind??request.op);
            const result=request?.op==="read"?{op:request.op,undoDepth:0,redoDepth:0,views:[]}:{op:request?.op};
            const reply=data.kind?{kind:"warmup",...(failWarmup?{transportError:"kernelUnavailable"}:{})}:
              {id:data.id,output:JSON.stringify({protocolVersion:2,ok:true,documentId:request.documentId,revision:0,result})};
            queueMicrotask(()=>worker.onmessage?.({data:reply}));
          },
          terminate:terminated,
        };
        return worker as unknown as Worker;
      },
    }),()=>"doc-"+workers);
    const preheated=expect(operation.warmup()).rejects.toThrow("kernelUnavailable");
    expect(await operation.ensure(()=>true)).toBeUndefined();
    await preheated;
    expect(await operation.ensure(()=>true)).toBeUndefined();
    expect(post).toEqual(["warmup","warmup"]);
    expect(terminated).toHaveBeenCalledTimes(2);
    expect(operation.active()).toBeUndefined();
    expect(operation.locked()).toBe(false);
    expect(store.hasKernelReadBindingV2()).toBe(false);
    expect(store.hasKernelHistoryAuthority()).toBe(false);
    // An ordinary New remains available: no unknown authoring lease exists.
    expect(store.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},()=>null,()=>{},"replace")).toBe(true);
    failWarmup=false;
    expect(await operation.ensure(()=>true)).toBeDefined();
    expect(post).toEqual(["warmup","warmup","warmup","open","read"]);
    expect(operation.current()?.revision).toBe(0);
  });

  it("arms in the input event, accepts points during cold start, and submits only after open/read",async()=>{
    let release!:()=>void;
    let began!:()=>void;
    const beganOpen=new Promise<void>(r=>{began=r;});
    const f=fixture(()=>new Promise<void>(r=>{release=r;began();}));
    const start=f.box();
    expect(f.arm).toHaveBeenCalledOnce();
    expect(f.clients).toHaveLength(0);
    const [submit,current]=f.arm.mock.calls[0];
    expect(current()).toBe(true);
    const submitted=submit(pick);
    await start;await beganOpen;
    expect(f.clients[0].calls).toEqual(["open"]);
    expect(current()).toBe(true);
    release();await submitted;
    expect(f.clients[0].calls).toEqual(["open","read","execute","read"]);
    expect(f.report).toHaveBeenCalledWith("published");
    expect(current()).toBe(false);
  });
  it("does not open a stale primitive when New wins during WASM warmup",async()=>{
    let release!:()=>void;
    const f=fixture(undefined,()=>new Promise<void>(resolve=>{release=resolve;}));
    await f.box();
    expect(f.arm).toHaveBeenCalledOnce();
    expect(f.clients[0].calls).toEqual([]);
    const [submit,current]=f.arm.mock.calls[0],committed=submit(pick);
    f.switchWhileOpening();release();
    await committed;
    expect(current()).toBe(false);
    expect(f.clients[0].calls).toEqual([]);
    expect(f.operation.locked()).toBe(false);
  });

  it.each(["Escape","new command"])("cancels the queued final point on %s without sending a write",async change=>{
    let release!:()=>void,began!:()=>void;
    const beganOpen=new Promise<void>(r=>{began=r;});
    const f=fixture(()=>new Promise<void>(r=>{release=r;began();}));
    const gate=createExactLineStartGateV2();
    await f.box("",gate.request());await beganOpen;
    const [submit,current]=f.arm.mock.calls[0];
    const submitted=submit(pick);
    if(change==="Escape")gate.reset();else gate.request();
    release();await submitted;
    expect(current()).toBe(false);
    expect(f.clients[0].calls).toEqual(["open","read"]);
    expect(f.operation.current()?.revision).toBe(0);
    expect(f.report).not.toHaveBeenCalledWith("published");
  });

  it("does not retarget a queued final point after a document switch",async()=>{
    let release!:()=>void;
    let began!:()=>void;
    const beganOpen=new Promise<void>(r=>{began=r;});
    const f=fixture(()=>new Promise<void>(r=>{release=r;began();}));
    await f.box();await beganOpen;
    const [submit,current]=f.arm.mock.calls[0];
    const submitted=submit(pick);
    f.switchWhileOpening();release();await submitted;
    expect(current()).toBe(false);
    expect(f.clients.flatMap(c=>c.calls)).not.toContain("execute");
    expect(f.report).not.toHaveBeenCalledWith("published");
  });

  it("retries cold-start open on final point when initial warmup transiently fails",async()=>{
    let failWarmup=true;
    const f=fixture(undefined,async()=>{if(failWarmup)throw Error("transient");});
    await f.box();
    const [submit,current]=f.arm.mock.calls[0];
    await Promise.resolve();await Promise.resolve();
    expect(current()).toBe(true);
    failWarmup=false;
    await submit(pick);
    expect(f.report).toHaveBeenCalledWith("published");
    expect(f.operation.current()?.revision).toBe(1);
  });
});
