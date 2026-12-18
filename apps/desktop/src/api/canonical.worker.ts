import init, { body_archive_read, body_command } from "tomo-body-wasm";

const ready = init();
// Untagged or default production Workers cannot select stateless authorship.
const dispatch = self.name === "tomo-canonical-authoring" && __CANONICAL_KERNEL__
  ? body_command : body_archive_read;
self.onmessage = async ({ data: { id, input } }) => {
  try {
    await ready;
    self.postMessage({ id, output: dispatch(input) });
  } catch {
    self.postMessage({ id }); // client closes this worker and fails all pending requests
  }
};
