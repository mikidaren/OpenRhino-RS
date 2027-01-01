import { afterEach, describe, expect, it, vi } from "vitest";
import { createLocalAutosave, withinAutosaveLimit, type LocalAutosaveRecord, type LocalAutosaveStamp } from "./localAutosave";

afterEach(()=>vi.useRealTimers());

function fixture(capture=async (_signal:AbortSignal):Promise<string|false|undefined> => "model") {
  const session={};
  let stamp:LocalAutosaveStamp={session,revision:0};
  let stored:LocalAutosaveRecord|undefined;
  const write=vi.fn(async (record:LocalAutosaveRecord, signal:AbortSignal)=>{
    if(!signal.aborted)stored=record;
  });
  const read=vi.fn(async ()=>stored);
  const saver=createLocalAutosave({readStamp:()=>stamp,capture,storage:{read,write},delay:100});
  return {saver,read,write,stamp:(revision:number,next=session,kernel?:object)=>{stamp={session:next,revision,kernel};}};
}

describe("local autosave",()=>{
  it("does not autosave startup, duplicate observations, or an opened/restored project",async()=>{
    vi.useFakeTimers();
    const f=fixture();
    f.saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(f.write).not.toHaveBeenCalled();
    const other={};
    f.stamp(1,other,{});f.saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(f.write).not.toHaveBeenCalled();
    f.stamp(2,other);f.saver.observe();
    await vi.advanceTimersByTimeAsync(101);
    expect(f.write).toHaveBeenCalledTimes(1);
    f.saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(f.write).toHaveBeenCalledTimes(1);
    expect(await f.saver.read()).toMatchObject({text:"model"});
  });
  it("defers only pending captures on an anchor and still flushes immediately when hidden",async()=>{
    vi.useFakeTimers();
    const capture=vi.fn(async()=>"checkpoint");
    const f=fixture(capture);
    f.stamp(1);f.saver.observe();
    await vi.advanceTimersByTimeAsync(70);
    f.saver.defer();
    await vi.advanceTimersByTimeAsync(99);
    expect(capture).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(capture).toHaveBeenCalledTimes(1);
    f.stamp(2);f.saver.observe();f.saver.defer();f.saver.flush();
    expect(capture).toHaveBeenCalledTimes(2);
    f.saver.defer();await vi.advanceTimersByTimeAsync(200);
    expect(f.write).toHaveBeenCalledTimes(2);
  });
  it("debounces rapid host and kernel changes into one capture",async()=>{
    vi.useFakeTimers();
    const capture=vi.fn(async ()=>"final");
    const f=fixture(capture),session={};
    f.stamp(0,session);f.saver.observe();
    f.stamp(1,session,{});f.saver.observe();await vi.advanceTimersByTimeAsync(70);
    f.stamp(1,session,{});f.saver.observe();await vi.advanceTimersByTimeAsync(70);
    expect(capture).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(31);
    expect(capture).toHaveBeenCalledTimes(1);
    expect(await f.saver.read()).toMatchObject({text:"final"});
  });
  it("retries only a transient capture on the same stamp, with a bound",async()=>{
    vi.useFakeTimers();
    const capture=vi.fn<(_signal:AbortSignal)=>Promise<string|false|undefined>>()
      .mockResolvedValueOnce(false).mockResolvedValueOnce("after cancel");
    const f=fixture(capture);
    f.stamp(1);f.saver.observe();await vi.advanceTimersByTimeAsync(100);
    expect(f.write).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(100);
    expect(await f.saver.read()).toMatchObject({text:"after cancel"});
    capture.mockReset().mockResolvedValue(false);
    f.stamp(2);f.saver.observe();await vi.advanceTimersByTimeAsync(2000);
    expect(capture).toHaveBeenCalledTimes(4);
    expect(f.write).toHaveBeenCalledTimes(1);
    capture.mockReset().mockResolvedValueOnce(false).mockResolvedValue("obsolete");
    f.stamp(3);f.saver.observe();await vi.advanceTimersByTimeAsync(100);
    f.stamp(4,{});f.saver.observe();await vi.advanceTimersByTimeAsync(500);
    expect(capture).toHaveBeenCalledTimes(1);
    expect(f.write).toHaveBeenCalledTimes(1);
  });
  it("does not publish an obsolete capture even when an edit arrives before its observation",async()=>{
    vi.useFakeTimers();
    let resolveOld!:(text:string)=>void;
    const capture=vi.fn<(_signal:AbortSignal)=>Promise<string|undefined>>()
      .mockImplementationOnce(()=>new Promise(resolve=>{resolveOld=resolve;}))
      .mockResolvedValueOnce("new");
    const f=fixture(capture);
    f.stamp(1);f.saver.observe();await vi.advanceTimersByTimeAsync(101);
    f.stamp(2);resolveOld("old");await vi.advanceTimersByTimeAsync(1);
    expect(f.write).not.toHaveBeenCalled();
    f.saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(await f.saver.read()).toMatchObject({text:"new"});
  });
  it("aborts pending work on replacement/disposal and flushes only a changed stamp",async()=>{
    vi.useFakeTimers();
    let signal:AbortSignal|undefined;
    const capture=vi.fn(async (s:AbortSignal)=>{signal=s;return "edited";});
    const f=fixture(capture);
    f.saver.flush();expect(capture).not.toHaveBeenCalled();
    f.stamp(1);f.saver.observe();f.saver.flush();
    await vi.advanceTimersByTimeAsync(1);
    expect(capture).toHaveBeenCalledTimes(1);
    f.stamp(2,{});f.saver.observe();expect(signal?.aborted).toBe(true);
    f.saver.dispose();await vi.advanceTimersByTimeAsync(110);
    expect(capture).toHaveBeenCalledTimes(1);
  });
  it("rejects oversized UTF-8 payloads and silently handles storage errors",async()=>{
    expect(withinAutosaveLimit("a语",4)).toBe(true);
    expect(withinAutosaveLimit("a语",3)).toBe(false);
    expect(withinAutosaveLimit("",4)).toBe(false);
    vi.useFakeTimers();
    const f=fixture();
    f.write.mockRejectedValueOnce(new Error("quota"));
    f.read.mockRejectedValueOnce(new Error("unavailable"));
    f.stamp(1);f.saver.observe();await vi.advanceTimersByTimeAsync(110);
    expect(await f.saver.read()).toBeUndefined();
  });
});

describe("rolling recovery admission",()=>{
  it("admits real legal native project envelopes above the old 16MiB cap",()=>{
    expect(withinAutosaveLimit("x".repeat(17*1024*1024))).toBe(true);
  });
  it("associates writes with the actual current document id and reports failures",async()=>{
    vi.useFakeTimers();
    const session={},other={};
    let stamp:LocalAutosaveStamp={session,revision:0,projectId:"first-native"};
    const write=vi.fn(async(_row:LocalAutosaveRecord)=>{throw Error("Quota exceeded");}),status=vi.fn();
    const saver=createLocalAutosave({readStamp:()=>stamp,capture:async()=>"{\"app\":\"TOMO3D\"}",
      storage:{read:async()=>undefined,write},delay:100,onStatus:status});
    stamp={...stamp,revision:1};saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(write.mock.calls[0][0]).toMatchObject({projectId:"first-native"});
    expect(status).toHaveBeenCalledWith(expect.objectContaining({kind:"failed",message:expect.stringContaining("Quota exceeded")}));
    stamp={session:other,revision:0,projectId:"second-native"};saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(write).toHaveBeenCalledTimes(1);
    stamp={...stamp,revision:1};saver.observe();await vi.advanceTimersByTimeAsync(101);
    expect(write.mock.calls[1][0]).toMatchObject({projectId:"second-native"});
  });
});
