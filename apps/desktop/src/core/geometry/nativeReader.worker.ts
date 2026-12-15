import { packNative } from "./nativeTransfer";
// Private experiment. Match the npm 8.4.0 checksums in the distribution notice.
import init from "three/examples/jsm/libs/rhino3dm/rhino3dm.module.js";
import wasm from "three/examples/jsm/libs/rhino3dm/rhino3dm.wasm?url";
import { readImportableNative3dm } from "./nativeExchange";

self.onmessage = async ({data}:MessageEvent<Uint8Array>) => {
  try {
    const url = new URL(wasm, self.location.href);
    if (url.origin !== self.location.origin) throw Error("Local WASM required");
    const response = await fetch(url, {mode:"same-origin",credentials:"omit",redirect:"error"});
    if (!response.ok) throw Error("Local WASM unavailable");
    const bytes = await response.arrayBuffer();
    const hash = new Uint8Array(await crypto.subtle.digest("SHA-256",bytes));
    if (Array.from(hash,b=>b.toString(16).padStart(2,"0")).join("") !== "6b2db3e30f39828d53aedcd8d55def981c2ad438747cc2cacd6a2f2d0f77acfc")
      throw Error("Unexpected WASM version");
    const plan = readImportableNative3dm(await init({wasmBinary:new Uint8Array(bytes)}),data,true);
    const packed = packNative(plan);
    self.postMessage({plan:packed.plan}, {transfer:packed.transfer});
  } catch(e) {
    self.postMessage({error:e instanceof Error && e.message.length < 180?e.message:"Invalid file"});
  }
};
