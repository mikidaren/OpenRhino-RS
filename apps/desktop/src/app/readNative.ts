import { unpackNative } from "../core/geometry/nativeTransfer";
import type { Native3dmPlan } from "../core/geometry/nativeExchange";

export async function readNative(bytes:Uint8Array) {
  const worker = new Worker(new URL("../core/geometry/nativeReader.worker.ts", import.meta.url), {type:"module"});
  let timer:number|undefined;
  try {
    return await new Promise<Exclude<Native3dmPlan,{status:"empty"}>>((resolve,reject)=>{
      timer=window.setTimeout(()=>reject(Error("Reader timed out")),30000);
      worker.onerror=()=>reject(Error("Local 3DM reader unavailable"));
      worker.onmessageerror=()=>reject(Error("Invalid local 3DM response"));
      worker.onmessage=({data})=>{
        if (data?.plan?.status !== "complete") return reject(Error(data?.error || "Incomplete import"));
        try { resolve(unpackNative(data.plan)); }
        catch { reject(Error("Invalid local 3DM response")); }
      };
      worker.postMessage(bytes,[bytes.buffer]);
    });
  } finally {
    clearTimeout(timer);
    worker.terminate();
  }
}
