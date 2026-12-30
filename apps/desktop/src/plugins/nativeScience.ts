import { invoke } from "@tauri-apps/api/core";
import type { ScienceJob, ScienceQuery, ScienceResult } from "./science";

type Input = Omit<ScienceJob, "url">;
type Output = Pick<ScienceResult, "hits" | "factors" | "beam" | "solar" | "radiation">;

// TS01–TS03 mirror trace/science_packet.rs. Typed array slices can share larger buffers.
export function sciencePacket({ vertices, placements, labels, mask, query }: Input): Uint8Array {
  const arrays = [vertices, placements, labels, mask?.tiles, mask?.maps, query.rays, query.probes, query.sun?.direction];
  if (query.radiation) {
    if (query.schedule) throw new Error("Separate series and instantaneous radiation queries");
    arrays.push(query.radiation.environment, query.radiation.surfaces);
  }
  const extra = query.schedule ? 12 + query.schedule.weather.byteLength : 0;
  const size = arrays.reduce((sum, a) => sum + 4 + (a?.byteLength ?? 0), 20 + extra);
  const bytes = new Uint8Array(size);
  const header = new DataView(bytes.buffer);
  bytes.set([84, 83, 48, query.radiation ? 51 : query.schedule ? 50 : 49]);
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
  if (query.schedule) {
    const { stepsPerHour, groupHours, weather } = query.schedule;
    header.setUint32(offset, stepsPerHour, true);
    header.setUint32(offset + 4, groupHours, true);
    header.setUint32(offset + 8, weather.byteLength, true);
    bytes.set(new Uint8Array(weather.buffer, weather.byteOffset, weather.byteLength), offset + 12);
  }
  return bytes;
}

export function scienceReply(bytes: ArrayBuffer, query: Omit<ScienceQuery, "classes">): Output {
  if (query.radiation && query.schedule) throw new Error("Separate series and instantaneous radiation queries");
  const rayLen = query.rays?.length ?? 0;
  const probeLen = query.probes?.length ?? 0;
  if (rayLen % 6 !== 0 || probeLen % 6 !== 0) throw new Error("Invalid native science query shape");
  const hits = (rayLen / 6) * 5;
  const points = probeLen / 6;
  const factors = query.samples ? points * 8 : 0;
  const beam = query.sun ? points : 0;
  const radiation = query.radiation ? points * 25 : 0;
  const s = query.schedule;
  if (s && (!Number.isInteger(s.stepsPerHour) || s.stepsPerHour <= 0 || !Number.isInteger(s.groupHours) || s.groupHours <= 0 || s.weather.length % (4 * s.stepsPerHour * s.groupHours) !== 0)) {
    throw new Error("Invalid native science schedule shape");
  }
  const solar = s ? 2 * points * (s.weather.length / (4 * s.stepsPerHour * s.groupHours)) : 0;
  const expected = hits + factors + beam + solar + radiation;
  if (!(bytes instanceof ArrayBuffer) || !Number.isSafeInteger(expected) || expected < 0 || bytes.byteLength !== 8 * expected) {
    throw new Error("Invalid native science result length");
  }
  const values = new Float64Array(bytes);
  return {
    hits: query.rays && values.subarray(0, hits),
    factors: factors ? values.subarray(hits, hits + factors) : undefined,
    beam: beam ? values.subarray(hits + factors, hits + factors + beam) : undefined,
    radiation: radiation ? values.subarray(hits + factors + beam) : undefined,
    solar: solar ? values.subarray(hits + factors + beam) : undefined,
  };
}

export async function nativeScience(job: Input): Promise<Output> {
  const reply = await invoke<ArrayBuffer>("render_science", sciencePacket(job));
  return scienceReply(reply, job.query);
}
