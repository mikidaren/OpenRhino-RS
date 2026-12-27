import { sketchUpAsset } from "./skp";
self.onmessage = async ({ data: file }: MessageEvent<File>) => {
  try {
    const bytes = sketchUpAsset(new Uint8Array(await file.arrayBuffer()));
    self.postMessage({ bytes }, { transfer: [bytes] });
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message : String(error) });
  }
};
