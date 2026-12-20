import {describe,expect,it,vi} from "vitest";
import {createKernelSessionV2Client} from "./kernelSessionV2";

function harness(){
  const worker={onmessage:null as ((event:{data:unknown})=>void)|null,
    onerror:null as (()=>void)|null,onmessageerror:null as (()=>void)|null,postMessage:vi.fn(),terminate:vi.fn()};
  const client=createKernelSessionV2Client({native:false,makeWorker:()=>worker as unknown as Worker,timeoutMs:15});
  return {client,worker,open:()=>client.send(JSON.stringify({protocolVersion:2,documentId:"box",op:"open"}))};
}
describe("worker warmup delivery",()=>{
  it("shares a successful initialization without starting another worker job",async()=>{
    const {client,worker}=harness();
    const waiting=client.warmup();
    expect(client.warmup()).toBe(waiting);
    worker.onmessage?.({data:{kind:"warmup"}});
    await waiting;await client.warmup();
    expect(worker.postMessage.mock.calls).toEqual([[{kind:"warmup"}]]);
  });
  it.each(["warmup-error","worker-error","message-error","dispose","timeout"] as const)(
    "%s settles both warmup and an in-flight document request and never reuses the failed worker",async cause=>{
      vi.useFakeTimers();
      try{
        const {worker,client,open}=harness();
        const warm=expect(client.warmup()).rejects.toThrow("kernelUnavailable"),request=open();
        if(cause==="warmup-error")worker.onmessage?.({data:{kind:"warmup",transportError:"kernelUnavailable"}});
        else if(cause==="worker-error")worker.onerror?.();
        else if(cause==="message-error")worker.onmessageerror?.();
        else if(cause==="dispose")client.dispose();
        else await vi.advanceTimersByTimeAsync(15);
        await warm;
        expect(await request).toMatchObject({kind:"transportError",code:"kernelUnavailable",uncertain:true});
        await expect(client.warmup()).rejects.toThrow("kernelUnavailable");
        expect(await open()).toMatchObject({code:"kernelUnavailable",uncertain:false});
        expect(worker.terminate).toHaveBeenCalledOnce();
        expect(vi.getTimerCount()).toBe(0);
      } finally{vi.useRealTimers();}
    });
});
