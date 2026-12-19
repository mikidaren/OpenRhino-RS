import { invoke } from "@tauri-apps/api/core";

/** Native decoding capability; importing this adapter does not access a document. */
export function prepareNativeSkpV2(bytes: number[], bodyId: string): Promise<unknown> {
  return invoke("cad_prepare_skp_v2", {bytes, bodyId});
}
