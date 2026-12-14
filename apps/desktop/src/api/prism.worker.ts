import init, { prism_command } from "tomo-prism-wasm";

const ready = init();
self.onmessage = async ({ data: { id, input } }) => {
  try {
    await ready;
    self.postMessage({ id, output: prism_command(input) });
  } catch {
    self.postMessage({ id }); // client closes this worker and fails all pending requests
  }
};
