import init, { session_command_v2 } from "tomo-body-wasm";

import { initializeCachedKernelV2 } from "./kernelAssetCacheV2";

declare const __TOMO_KERNEL_WASM_SHA256__: string;

const initialize = () => import.meta.env.PROD
  ? initializeCachedKernelV2(init, new URL("./generated/prism_bg.wasm", import.meta.url), __TOMO_KERNEL_WASM_SHA256__)
  : init();

let ready: Promise<unknown> | undefined;

// Promise continuations registered during initialization run in FIFO order.
// Each Rust call is synchronous; Rust owns all sessions and geometry.
self.onmessage = async ({ data }) => {
  if (data?.kind === "warmup") {
    try { await (ready ??= initialize()); self.postMessage({ kind: "warmup" }); }
    catch { self.postMessage({ kind: "warmup", transportError: "kernelUnavailable" }); }
    return;
  }
  const id = data?.id;
  if (!Number.isSafeInteger(id) || id < 1 || typeof data.input !== "string") {
    self.postMessage({ id, transportError: "invalidRequest" });
    return;
  }
  try {
    await (ready ??= initialize());
    self.postMessage({ id, output: session_command_v2(data.input) });
  } catch {
    self.postMessage({ id, transportError: "kernelUnavailable" });
  }
};
