import {expect,it,vi} from "vitest";
import type {KernelSessionCommand,KernelSessionReply,KernelSessionTransport} from "../api/kernelSession";
import type {CanonicalReply} from "../api/canonicalKernel";
import witness from "./rhino/sketchRectangleExactPullWitness.json";
import {DocumentStore} from "./documentStore";
import {startDefaultKernelRead} from "./defaultKernelRead";
import {canonicalPart} from "./rhino/prismPilot";
import {ExactDocumentRegistry} from "./rhino/exactDocument";

function fixture() {
  const made:{id:string;commands:KernelSessionCommand[];open(reply:KernelSessionReply):void;dispose:ReturnType<typeof vi.fn>}[]=[];
  const create=(id:string):KernelSessionTransport=>{
    let open!:(reply:KernelSessionReply)=>void;
    const promise=new Promise<KernelSessionReply>(resolve=>{open=resolve;});
    const channel={id,commands:[] as KernelSessionCommand[],open,dispose:vi.fn()};
    made.push(channel);
    return {dispose:channel.dispose, request(cmd){
      channel.commands.push(cmd);
      return cmd.op==="open"?promise:Promise.resolve({ok:true,protocolVersion:1,documentId:id,revision:0,bodies:[]});
    }};
  };
  const complete=(i:number)=>made[i]!.open({ok:true,protocolVersion:1,documentId:made[i]!.id,revision:0,bodies:[]});
  const drained=async()=>{for(let i=0;i<5;i++)await Promise.resolve();};
  return {create,made,complete,drained};
}
it("StrictMode cleanup before Open ack closes its own old id, not the replacement generation",async()=>{
  const store=new DocumentStore<null>(),f=fixture(),failed=vi.fn();
  const cleanup=startDefaultKernelRead(store,failed,f.create)!;
  expect(startDefaultKernelRead(store,failed,f.create)).toBeUndefined(); // one active session per document
  cleanup();
  const next=startDefaultKernelRead(store,failed,f.create)!;
  expect(f.made[0]!.id).not.toBe(f.made[1]!.id);
  f.complete(1);await f.drained();const view=store.getKernelReadProjection()!;
  expect(view.documentId).toBe(f.made[1]!.id);
  f.complete(0);await f.drained();
  expect(store.getKernelReadProjection()).toBe(view);
  expect(f.made[0]!.commands).toEqual([{op:"open"},{op:"close",expectedRevision:0}]);
  expect(f.made[0]!.dispose).toHaveBeenCalledOnce();
  expect(f.made[1]!.commands).toEqual([{op:"open"}]);expect(failed).not.toHaveBeenCalled();next();
});
it("verified exact file replacement retires an empty bootstrap and gets no competing blank owner",async()=>{
  const store=new DocumentStore<null>(),f=fixture(),failed=vi.fn(),nil=()=>null;
  const cleanup=startDefaultKernelRead(store,failed,f.create)!;
  const part=canonicalPart(witness as unknown as Extract<CanonicalReply,{ok:true}>,"Default");
  const registry=ExactDocumentRegistry.from([part.owner]);
  expect(store.commit({exactRegistry:registry,sceneMeshes:[part.mesh],sceneCurves:[]},nil,nil,"replace")).toBe(true);
  cleanup();f.complete(0);await f.drained();
  expect(store.getSnapshot().exactRegistry).toBe(registry);
  expect(store.getKernelReadProjection()).toBeUndefined();
  expect(startDefaultKernelRead(store,failed,f.create)).toBeUndefined();
  expect(f.made).toHaveLength(1);expect(failed).not.toHaveBeenCalled();
});
it("reports unavailable Worker and never falls back to a legacy exact authoring commit",async()=>{
  const store=new DocumentStore<null>(),error=vi.fn(),nil=()=>null;
  const cleanup=startDefaultKernelRead(store,error,()=>({request:()=>Promise.reject(Error("kernelUnavailable")),dispose:vi.fn()}))!;
  await Promise.resolve();await Promise.resolve();
  const part=canonicalPart(witness as unknown as Extract<CanonicalReply,{ok:true}>,"Default");
  expect(store.commit({exactRegistry:ExactDocumentRegistry.from([part.owner]),sceneMeshes:[part.mesh]},nil,nil)).toBe(false);
  expect(store.getKernelReadProjection()).toBeUndefined();
  expect(error).toHaveBeenCalledWith(expect.stringContaining("Exact authoring is closed"));
  expect(store.commit({sceneMeshes:[{...part.mesh,id:"ordinary-skp"}]},nil,nil)).toBe(true);
  cleanup();
});
