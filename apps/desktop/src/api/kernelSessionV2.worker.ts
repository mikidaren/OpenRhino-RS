import init, { session_command_v2 } from "tomo-body-wasm";

let ready: Promise<unknown> | undefined;

// Promise continuations registered during initialization run in FIFO order.
// Each Rust call is synchronous; Rust owns all sessions and geometry.
self.onmessage = async ({ data }) => {
  if (data?.kind === "warmup") {
    try { await (ready ??= init()); self.postMessage({ kind: "warmup" }); }
    catch { self.postMessage({ kind: "warmup", transportError: "kernelUnavailable" }); }
    return;
  }
  const id = data?.id;
  if (!Number.isSafeInteger(id) || id < 1 || typeof data.input !== "string") {
    self.postMessage({ id, transportError: "invalidRequest" });
    return;
  }
  try {
    await (ready ??= init());
    self.postMessage({ id, output: session_command_v2(data.input) });
  } catch {
    self.postMessage({ id, transportError: "kernelUnavailable" });
  }
};
