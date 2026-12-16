import {afterEach,expect,it,vi} from "vitest";
import {createPackedCadBrowserTransport} from "./packedCadBrowserTransport";
import type {PackedCadReply} from "./packedCadWorkerCore";

afterEach(()=>vi.unstubAllGlobals());

it("a buffered callback from a cancelled Worker cannot clear or terminate a replacement request",async()=>{
  type Listener=(event:{data:PackedCadReply})=>void;
  const instances:WorkerFixture[]=[];
  class WorkerFixture {
    readonly intercept=new Map<string,Listener>();
    readonly terminate=vi.fn();
    readonly postMessage=vi.fn();
    constructor(){instances.push(this);}
    addEventListener(kind:string,listener:Listener){this.intercept.set(kind,listener);}
    removeEventListener(kind:string){this.intercept.delete(kind);}
  }
  vi.stubGlobal("Worker",WorkerFixture);
  const owner=createPackedCadBrowserTransport();
  const request=(requestId:number,abort:AbortController)=>owner.request({
    requestId,geometryRevision:1,visibilityRevision:1,coords:new Float64Array(6),lineCount:1,
  },abort.signal);
  const reply=(requestId:number):PackedCadReply=>({requestId,geometryRevision:1,visibilityRevision:1,status:"unsupported"});
  const oldAbort=new AbortController();
  const first=request(1,oldAbort);
  const before=expect(first).rejects.toThrow("aborted");
  const queuedMessage=instances[0].intercept.get("message")!;
  const queuedError=instances[0].intercept.get("error")!;
  oldAbort.abort();
  await before;
  expect(instances[0].terminate).toHaveBeenCalledOnce();
  const next=request(2,new AbortController());
  queuedMessage({data:reply(1)});
  queuedError({data:reply(1)});
  expect(instances[1].terminate).not.toHaveBeenCalled();
  await expect(request(3,new AbortController())).rejects.toThrow("unavailable");
  instances[1].intercept.get("message")!({data:reply(2)});
  await expect(next).resolves.toEqual(reply(2));
  owner.dispose();
  expect(instances[1].terminate).toHaveBeenCalledOnce();
});
