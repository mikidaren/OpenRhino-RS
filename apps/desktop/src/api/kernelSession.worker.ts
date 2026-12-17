import init, { session_command } from "tomo-body-wasm";

let ready: Promise<unknown> | undefined;

// Promise continuations registered during initialization run in FIFO order.
// Each Rust call is synchronous; Rust keeps one session per document id.
self.onmessage = async ({ data }) => {
  const id = data?.id;
  if (!Number.isSafeInteger(id) || id < 1 || typeof data.input !== "string") {
    self.postMessage({ id, transportError: "invalidRequest" });
    return;
  }
  try {
    await (ready ??= init());
    self.postMessage({ id, output: session_command(data.input) });
  } catch {
    self.postMessage({ id, transportError: "kernelUnavailable" });
  }
};
