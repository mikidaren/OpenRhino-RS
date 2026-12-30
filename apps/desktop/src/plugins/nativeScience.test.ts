import { expect, it } from "vitest";
import { sciencePacket, scienceReply } from "./nativeScience";

it("writes TS01 little-endian lengths, sliced arrays and unaligned mask data without detaching input", () => {
  const vertices = new Float32Array([20, 1, 2, 3, 30]);
  const bytes = sciencePacket({
    vertices: vertices.subarray(1,4), placements: new Float32Array([5]), labels: new Uint8Array([1]),
    mask: { tiles: new Float32Array([0.5]), maps: new Uint8Array([42, 9]), assetBase: 2 },
    query: { samples: 4096, sun: { dni: 818.125, direction: new Float32Array([0,0,1]) } },
  });
  const view = new DataView(bytes.buffer);
  expect(new TextDecoder().decode(bytes.subarray(0,4))).toBe("TS01");
  expect(view.getUint32(4,true)).toBe(4096);
  expect(view.getUint32(8,true)).toBe(2);
  expect(view.getFloat64(12,true)).toBe(818.125);
  expect(view.getUint32(20,true)).toBe(12);
  expect(view.getFloat32(24,true)).toBe(1);
  expect(view.getFloat32(40,true)).toBe(5);
  expect(bytes[48]).toBe(1);
  expect(view.getFloat32(53,true)).toBe(0.5);
  expect([...bytes.slice(61,63)]).toEqual([42,9]);
  expect(view.getFloat32(bytes.length-4,true)).toBe(1);
  expect(vertices.length).toBe(5);
});

it("splits mixed queries by ray and probe counts and refuses partial output", () => {
  const query = { rays: new Float32Array(12), probes: new Float32Array(6), samples: 1024,
    sun: { dni: 900, direction: new Float32Array([0,0,1]) } };
  const bytes = new Float64Array([2,1,0,0,-1,-1,-1,0,0,0, 1,0,0,0,0.5,0,0,0.5, 900]).buffer;
  const result = scienceReply(bytes, query);
  expect(result.hits).toHaveLength(10);
  expect(result.factors?.[4]).toBe(0.5);
  expect(result.beam?.[0]).toBe(900);
  expect(() => scienceReply(bytes.slice(0,-8),query)).toThrow(/length/);
  expect(scienceReply(bytes.slice(0,80),{ rays: query.rays }).beam).toBeUndefined();
});

it("appends TS02 time groups without changing TS01 beam offsets", () => {
  const probes = new Float32Array([0,0,1,0,0,1]);
  const sun = { direction: new Float32Array([0,0,1]), dni: 800 };
  const schedule = { stepsPerHour: 1, groupHours: 1, weather: new Float32Array([0,0,1,800,0,0,-1,0]) };
  const query = { probes, sun, schedule };
  const packet = sciencePacket({ vertices: new Float32Array(), labels: new Uint8Array(), query });
  const view = new DataView(packet.buffer);
  expect(packet[3]).toBe(50);
  expect(view.getUint32(packet.length-36,true)).toBe(32);
  expect(view.getFloat32(packet.length-20,true)).toBe(800);
  const r = scienceReply(new Float64Array([800,1,0.8,0,0]).buffer, query);
  expect([...r.beam!]).toEqual([800]);
  expect([...r.solar!]).toEqual([1,0.8,0,0]);
});

it("keeps TS03 irradiance rows aligned after view factors", () => {
  const radiation = { environment: new Float32Array(9), surfaces: new Float32Array(0) };
  const query = { probes: new Float32Array(12), samples: 256, radiation };
  const packet = sciencePacket({ vertices: new Float32Array(), labels: new Uint8Array(), query });
  expect(packet[3]).toBe(51);
  const reply = Float64Array.from({ length: 66 }, (_, i) => i);
  const parsed = scienceReply(reply.buffer, query);
  expect(parsed.factors).toHaveLength(16);
  expect(parsed.radiation?.[24]).toBe(40);
  expect(parsed.radiation?.[49]).toBe(65);
  expect(() => scienceReply(reply.buffer.slice(8), query)).toThrow(/length/);
});
