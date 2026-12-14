import init, { body_command } from "tomo-body-wasm";

const ready = init();
self.onmessage = async ({ data: { id, input } }) => {
  try {
    await ready;
    self.postMessage({ id, output: body_command(input) });
  } catch {
    self.postMessage({ id }); // client closes this worker and fails all pending requests
  }
};
