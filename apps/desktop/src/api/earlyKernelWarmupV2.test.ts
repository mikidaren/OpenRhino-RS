import {describe,expect,it,vi} from "vitest";
import {createEarlyKernelWarmupV2} from "./earlyKernelWarmupV2";
const deferred=()=>{let resolve!:()=>void,reject!:(e:Error)=>void;const promise=new Promise<void>((r,j)=>{resolve=r;reject=j;});return {promise,resolve,reject};};
function client(){const ready=deferred();return {ready,warmup:vi.fn(()=>ready.promise),dispose:vi.fn()};}
describe("early, single-consumer exact browser worker bootstrap",()=>{
  it("starts one actual warm transport and transfers ownership while pending",async()=>{
    const c=client(),make=vi.fn(()=>c),early=createEarlyKernelWarmupV2(make);
    early.start();early.start();
    expect(make).toHaveBeenCalledTimes(1);expect(c.warmup).toHaveBeenCalledTimes(1);
    expect(early.take()).toBe(c);expect(early.take()).toBeUndefined();
    early.start();expect(make).toHaveBeenCalledTimes(1);
    c.ready.resolve();await c.ready.promise;expect(c.dispose).not.toHaveBeenCalled();
  });
  it("does not start a redundant worker if the normal workspace wins the race",()=>{
    const make=vi.fn(()=>client()),early=createEarlyKernelWarmupV2(make);
    expect(early.take()).toBeUndefined();early.start();early.start();
    expect(make).not.toHaveBeenCalled();
  });
  it("cleans up unclaimed failures and lets the workspace fall back",async()=>{
    const c=client(),make=vi.fn(()=>c),early=createEarlyKernelWarmupV2(make);
    early.start();c.ready.reject(Error("offline"));await Promise.resolve();
    expect(c.dispose).toHaveBeenCalledTimes(1);expect(early.take()).toBeUndefined();
    early.start();expect(make).toHaveBeenCalledTimes(1);
  });
  it("does not dispose a failed transport after the workspace takes ownership",async()=>{
    const c=client(),early=createEarlyKernelWarmupV2(()=>c);
    early.start();expect(early.take()).toBe(c);
    c.ready.reject(Error("offline"));await Promise.resolve();expect(c.dispose).not.toHaveBeenCalled();
  });
  it("handles synchronous worker construction and warmup failures",()=>{
    const bad=createEarlyKernelWarmupV2(()=>{throw Error("blocked worker");});
    expect(()=>bad.start()).not.toThrow();expect(bad.take()).toBeUndefined();
    const c={warmup:()=>{throw Error("blocked worker");},dispose:vi.fn()};
    const early=createEarlyKernelWarmupV2(()=>c);
    expect(()=>early.start()).not.toThrow();expect(c.dispose).toHaveBeenCalledTimes(1);expect(early.take()).toBeUndefined();
  });
});