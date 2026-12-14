import { importSkpBytes } from "./skpExchange";
import type { SkpImportOptions, SkpSceneImportResult } from "./skpExchange";

export interface SkpReaderRequest {
  buffer: ArrayBuffer;
  options?: SkpImportOptions;
}

export type SkpReaderResponse =
  | { ok: true; result: SkpSceneImportResult }
  | { ok: false; error: string };

self.onmessage = (event: MessageEvent<SkpReaderRequest>) => {
  try {
    const { buffer, options } = event.data;
    const result = importSkpBytes(new Uint8Array(buffer), options);
    self.postMessage({ ok: true, result } satisfies SkpReaderResponse);
  } catch (error) {
    self.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error),
    } satisfies SkpReaderResponse);
  }
};
