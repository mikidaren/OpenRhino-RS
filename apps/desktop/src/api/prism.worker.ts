import init, { prism_archive_read, prism_command } from "tomo-prism-wasm";

// Only an explicitly opted-in Vite development server may dispatch writes.
const dispatch = __PRISM_WASM__ ? prism_command : prism_archive_read;
let ready: ReturnType<typeof init> | undefined;
self.onmessage = async ({ data: { id, input } }) => {
  try {
    await (ready ??= init());
    self.postMessage({ id, output: dispatch(input) });
  } catch {
    self.postMessage({ id }); // client closes this worker and fails all pending requests
  }
};
