import { invoke } from "@tauri-apps/api/core";
import type { ScienceJob, ScienceQuery, ScienceResult } from "./science";

type Input = Omit<ScienceJob, "url">;
type Output = Pick<ScienceResult, "hits" | "factors" | "beam">;

// TS01 mirrors trace/science_packet.rs. Typed array slices can share larger buffers.
export function sciencePacket({ vertices, placements, labels, mask, query }: Input): Uint8Array {
  const arrays = [vertices, placements, labels, mask?.tiles, mask?.maps, query.rays, query.probes, query.sun?.direction];
  const size = arrays.reduce((sum, a) => sum + 4 + (a?.byteLength ?? 0), 20);
  const bytes = new Uint8Array(size);
  const header = new DataView(bytes.buffer);
  bytes.set([84, 83, 48, 49]);
  header.setUint32(4, query.samples ?? 0, true);
  header.setUint32(8, mask?.assetBase ?? 0, true);
  header.setFloat64(12, query.sun?.dni ?? 0, true);
  let offset = 20;
  for (const array of arrays) {
    header.setUint32(offset, array?.byteLength ?? 0, true);
    offset += 4;
    if (!array) continue;
    bytes.set(new Uint8Array(array.buffer, array.byteOffset, array.byteLength), offset);
    offset += array.byteLength;
  }
  return bytes;
}

export function scienceReply(bytes: ArrayBuffer, query: Omit<ScienceQuery, "classes">): Output {
  const hits = (query.rays?.length ?? 0) / 6 * 5;
  const points = (query.probes?.length ?? 0) / 6;
  const factors = query.samples ? points * 8 : 0;
  const beam = query.sun ? points : 0;
  if (!(bytes instanceof ArrayBuffer) || bytes.byteLength !== 8 * (hits + factors + beam)) {
    throw new Error("Invalid native science result length");
  }
  const values = new Float64Array(bytes);
  return {
    hits: query.rays && values.subarray(0, hits),
    factors: factors ? values.subarray(hits, hits + factors) : undefined,
    beam: beam ? values.subarray(hits + factors) : undefined,
  };
}

export async function nativeScience(job: Input): Promise<Output> {
  const reply = await invoke<ArrayBuffer>("render_science", sciencePacket(job));
  return scienceReply(reply, job.query);
}
