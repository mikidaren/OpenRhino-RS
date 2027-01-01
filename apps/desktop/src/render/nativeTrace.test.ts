import { afterEach, expect, it, vi } from "vitest";
import { NativeTrace, renderPacket } from "./nativeTrace";
import type { TraceInput } from "./trace";

const host = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => host);
const input: TraceInput = {
  vertices: new Float32Array(36),
  tiles: new Float32Array(13),
  emission: new Float32Array(),
  atlas: new Uint8Array(32),
  assetBase: 0,
  url: "",
  width: 2,
  height: 1,
  params: new Float32Array(30),
  fixtures: new Float32Array(),
  grading: new Float32Array(8),
  sky: new Uint8Array([1, 2, 3, 4]),
  stride: 1,
};
const pass = { spp: 64, transparent: true, denoise: true };
const signal = new AbortController().signal;
afterEach(() => vi.resetAllMocks());

it("encodes only the exact binary view with an explicit byte length", () => {
  const sky = new Uint8Array([11, 1, 2, 3, 4, 22]).subarray(1, 5);
  const packet = renderPacket(17, { ...input, sky }, pass, false);
  const view = new DataView(packet.buffer);
  expect(new TextDecoder().decode(packet.slice(0, 4))).toBe("TR01");
  expect([4, 8, 12, 16, 28].map((i) => view.getUint32(i, true))).toEqual([17, 6, 64, 1, 120]);
  expect([...packet.slice(-12, -8)]).toEqual([1, 2, 3, 4]);
});

it("leaves web rendering alone and falls back on missing desktop commands", async () => {
  const session = new NativeTrace();
  host.isTauri.mockReturnValue(false);
  expect(await session.run(input, pass, signal, vi.fn())).toBeUndefined();
  expect(host.invoke).not.toHaveBeenCalled();
  host.isTauri.mockReturnValue(true);
  host.invoke.mockRejectedValue(Error("unavailable"));
  expect(await session.run(input, pass, signal, vi.fn())).toBeUndefined();
  expect(host.invoke.mock.calls.map((c) => c[0])).toEqual(["render_trace_start", "render_trace_close"]);
});

it("reuses only immutable scene arrays and delivers strips without the binary header", async () => {
  host.isTauri.mockReturnValue(true);
  const session = new NativeTrace(),
    paint = vi.fn();
  const uploads: number[][] = [];
  let end = false;
  host.invoke.mockImplementation(async (command, arg) => {
    if (command === "render_trace_start") uploads.push([arg[8] & 1, arg.byteLength]);
    if (command === "render_trace_next") {
      end = !end;
      return end ? new Uint32Array([0, 1, 3, 4]).buffer : new ArrayBuffer(8);
    }
  });
  for (const frame of [
    input,
    { ...input, params: input.params.slice() },
    { ...input, sky: input.sky.slice() },
    { ...input, atlas: input.atlas.slice() },
  ])
    await session.run(frame, pass, signal, paint);
  await session.close();
  expect(uploads.map(([flag]) => flag)).toEqual([1, 0, 0, 1]);
  expect(uploads.slice(1, 3)).toEqual([[0, 204], [0, 208]]);
  expect(paint.mock.calls[0][2].byteLength).toBe(8);
  expect(host.invoke.mock.calls.slice(-1)[0]?.[0]).toBe("render_trace_close");
});

it("aborting a pending frame closes the session without restarting on the web", async () => {
  host.isTauri.mockReturnValue(true);
  const cancel = new AbortController();
  host.invoke.mockImplementation(async (cmd) => {
    if (cmd === "render_trace_next") cancel.abort();
  });
  const session = new NativeTrace();
  await expect(session.run(input, pass, cancel.signal, vi.fn())).rejects.toMatchObject({ name: "AbortError" });
  expect(host.invoke.mock.calls.slice(-1)[0]?.[0]).toBe("render_trace_close");
});

it("carries solar shadow disable in the backward-compatible TR01 flag for full and reused beauty frames, never science guides",()=>{
  const flags=(upload:boolean)=>new DataView(renderPacket(17,{...input,shadowsEnabled:false},pass,upload).buffer).getUint32(8,true);
  expect(flags(true)).toBe(15);expect(flags(false)).toBe(14);
  const science={labels:new Uint32Array(),segments:new Float32Array(),far:1};
  expect(new DataView(renderPacket(17,{...input,shadowsEnabled:false},science,false).buffer).getUint32(8,true)).toBe(0);
});
