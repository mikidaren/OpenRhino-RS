import {invoke} from "@tauri-apps/api/core";
import {describe,expect,it,vi} from "vitest";
import {createNativeTomoAiStageDelivery} from "./nativeTomoAiStageDeliveryV2";
import type {StageKey} from "./nativeTomoAiStageProjectionV2";

vi.mock("@tauri-apps/api/core",()=>({invoke:vi.fn()}));

const key=(sequence:number,runId="first"):StageKey=>({
  runId,sequence,source:{documentId:"live",revision:9},previewSha256:"a".repeat(64),
});

describe("native stage request delivery",()=>{
  it("retires pending IPC without decoding it and skips cancelled queued work before invoking native",async()=>{
    const delivery=createNativeTomoAiStageDelivery();
    const invokeMock=vi.mocked(invoke);
    const signal=new AbortController();
    let finish!: (bytes:ArrayBuffer)=>void;
    invokeMock.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
    const inFlight=delivery.load(key(1),signal.signal);
    await vi.waitFor(()=>expect(invokeMock).toHaveBeenCalledOnce());

    const superseded=delivery.load(key(2),signal.signal);
    delivery.retire();
    signal.abort();
    const worker=vi.fn();
    vi.stubGlobal("Worker",worker);
    try{
      finish(new ArrayBuffer(64));
      expect(await inFlight).toBeUndefined();
      expect(await superseded).toBeUndefined();
      expect(invokeMock).toHaveBeenCalledOnce();
      expect(worker).not.toHaveBeenCalled();
      invokeMock.mockResolvedValueOnce(new ArrayBuffer(0));
      await delivery.load(key(3,"new-run"),new AbortController().signal);
      expect(invokeMock).toHaveBeenLastCalledWith("tomoai_desktop_progress_viewport",{
        id:"new-run",sequence:3,sha256:"a".repeat(64),baseSequence:null,
      });
    }finally{
      delivery.retire();
      vi.unstubAllGlobals();
    }
  });
});
