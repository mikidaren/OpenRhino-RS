import { afterEach, expect, it, vi } from "vitest";
import { PerspectiveCamera, Vector3 } from "three";
import { coefficients, controls, neutral, presets, validAtmosphere } from "./atmosphere";
import { aspectOf, cropped, frame, formats } from "./frame";
import { edgeLayer, inkedPng, type EdgeInput } from "./edgeOverlay";
import { remember, comparePng, type StillRecord } from "./history";
import { controlFrame } from "./controlPack";
import type { Studio } from "./studio";

it("atmosphere: validAtmosphere rejects non-finite and out-of-range values", () => {
  expect(validAtmosphere({ ...neutral })).toBe(true);
  expect(validAtmosphere({ ...neutral, kelvin: NaN } as never)).toBe(false);
  expect(validAtmosphere({ ...neutral, kelvin: 1000 } as never)).toBe(false);
  expect(validAtmosphere({ ...neutral, highlights: NaN } as never)).toBe(false);
  expect(validAtmosphere(null as never)).toBe(false);
});

it("atmosphere: coefficients stays finite for degenerate inputs", () => {
  const bad = { ...neutral, kelvin: 0, distance: 0, sun: NaN, density: Infinity } as never;
  const out = coefficients(bad, NaN);
  expect(out).toBeInstanceOf(Float32Array);
  for (const v of out) expect(Number.isFinite(v)).toBe(true);
  const good = coefficients(neutral, 1);
  expect([...good.slice(0, 6)]).toEqual([1, 1, 1, 1, 1, 1]);
});

it("atmosphere: validAtmosphere accepts optional finite highlights", () => {
  expect(validAtmosphere({ ...neutral, highlights: 5 } as never)).toBe(true);
});

it("frame: aspectOf rejects malformed and non-positive ratios", () => {
  for (const s of ["", "abc", "1", "1:", ":2", "1:0", "0:1", "1:-2", "NaN:1", "1:NaN"]) {
    expect(aspectOf(s)).toBe(0);
  }
  expect(aspectOf("16:9")).toBeCloseTo(16 / 9);
  for (const f of formats) expect(aspectOf(f)).toBeGreaterThan(0);
});

it("frame: frame guards zero/negative/NaN view and ratio", () => {
  expect(frame(0, 1.5)).toEqual({ x: 1, y: 1 });
  expect(frame(1.5, 0)).toEqual({ x: 1, y: 1 });
  expect(frame(NaN, 1.5)).toEqual({ x: 1, y: 1 });
  expect(frame(1.5, NaN)).toEqual({ x: 1, y: 1 });
  expect(frame(-1, 1.5)).toEqual({ x: 1, y: 1 });
});

it("frame: cropped returns the same camera for invalid inputs and does not mutate", () => {
  const camera = new PerspectiveCamera(40, 1.5);
  const before = camera.projectionMatrix.clone();
  expect(cropped(camera, 0, 1.5)).toBe(camera);
  expect(cropped(camera, 1.5, 0)).toBe(camera);
  expect(cropped(camera, NaN, 1.5)).toBe(camera);
  expect(camera.projectionMatrix).toEqual(before);
  const out = cropped(camera, 1.5, 16 / 9);
  expect(out).not.toBe(camera);
  expect(camera.projectionMatrix).toEqual(before);
});

it("frame: valid frame satisfies corner mapping", () => {
  const { x, y } = frame(1.5, 16 / 9);
  expect((x * 1.5) / y).toBeCloseTo(16 / 9);
  expect(Math.max(x, y)).toBe(1);
});

it("edgeOverlay: edgeLayer returns undefined with no segments", async () => {
  const input = {
    url: "x", width: 4, height: 4, vertices: new Float32Array(), params: new Float32Array(4),
  } as EdgeInput;
  const ac = new AbortController();
  expect(await edgeLayer(input, ac.signal)).toBeUndefined();
});

it("edgeOverlay: edgeLayer rejects invalid dimensions", async () => {
  const input = {
    url: "x", width: 0, height: 4, vertices: new Float32Array(), params: new Float32Array(4),
    edges: { segments: new Float32Array([0, 0, 1, 1]), stroke: { width: 1, opacity: 1 } },
  } as EdgeInput;
  const ac = new AbortController();
  await expect(edgeLayer(input, ac.signal)).rejects.toThrow();
});

it("edgeOverlay: inkedPng returns original blob with no segments", async () => {
  const blob = new Blob(["x"], { type: "image/png" });
  const input = {
    url: "x", width: 4, height: 4, vertices: new Float32Array(), params: new Float32Array(4),
  } as EdgeInput;
  const ac = new AbortController();
  const out = await inkedPng(blob, input, ac.signal);
  expect(out).toBe(blob);
});

it("history: remember caps at six and separates documents", () => {
  const frame = (id: number, documentId = "house") => ({ id, documentId } as StillRecord);
  let frames: StillRecord[] = [];
  for (let i = 0; i < 9; i++) frames = remember(frames, frame(i));
  expect(frames.map(f => f.id)).toEqual([8, 7, 6, 5, 4, 3]);
  expect(remember(frames, frame(9, "office")).map(f => f.id)).toEqual([9]);
});

it("history: remember supports maxItems and does not mutate caller", () => {
  const frame = (id: number) => ({ id, documentId: "d" } as StillRecord);
  const prev = [frame(1), frame(2), frame(3)];
  const snapshot = prev.map(f => f.id);
  const out = remember(prev, frame(4), 2);
  expect(out.map(f => f.id)).toEqual([4, 1]);
  expect(prev.map(f => f.id)).toEqual(snapshot);
  expect(remember(prev, frame(5), 0).map(f => f.id)).toEqual([5]);
});

it("history: comparePng rejects invalid image dimensions", async () => {
  const a = { naturalWidth: 0, naturalHeight: 10 } as HTMLImageElement;
  const b = { naturalWidth: 10, naturalHeight: 10 } as HTMLImageElement;
  await expect(comparePng(a, b, 50)).rejects.toThrow();
  const a2 = { naturalWidth: 10, naturalHeight: 10 } as HTMLImageElement;
  const b2 = { naturalWidth: NaN, naturalHeight: 10 } as HTMLImageElement;
  await expect(comparePng(a2, b2, 50)).rejects.toThrow();
});

it("controlPack: controlFrame freezes camera snapshot", () => {
  const shot = presets[0];
  const atmosphere = { ...shot.atmosphere };
  const params = new Float32Array(29);
  params[23] = 12;
  const camera = new PerspectiveCamera();
  camera.position.set(1, 2, 3);
  const studio = {
    current: camera, center: new Vector3(), radius: 5, style: 1,
    shot: () => shot, snapshot: () => ({ width: 1920, height: 1080, params }),
    scene: { segments: () => new Float32Array(), labels: new Uint32Array() },
    guideMask: () => undefined,
    visible: true,
  };
  const frame = controlFrame(studio as unknown as Studio, 1920, {
    format: "16:9", sky: shot.sky, metresPerUnit: 0.001, atmosphere, spp: 16, denoise: true, transparent: true,
  });
  expect(frame.camera.activeImage).toBe("Clay.png");
  expect(frame.camera.width).toBe(1920);
  expect(frame.segments).toBeInstanceOf(Float32Array);
});

class WorkerStub {
  static last: WorkerStub;
  onmessage?: (e: { data: unknown }) => void;
  onerror?: (e: ErrorEvent) => void;
  terminate = vi.fn();
  postMessage = vi.fn();
  constructor() { WorkerStub.last = this; }
}

it("edgeOverlay: worker is terminated on abort", async () => {
  vi.stubGlobal("Worker", WorkerStub);
  const input = {
    url: "x", width: 4, height: 4, vertices: new Float32Array(), params: new Float32Array(4),
    edges: { segments: new Float32Array([0, 0, 1, 1]), stroke: { width: 1, opacity: 1 } },
  } as EdgeInput;
  const ac = new AbortController();
  const p = edgeLayer(input, ac.signal);
  ac.abort();
  await expect(p).rejects.toBe(ac.signal.reason);
  expect(WorkerStub.last.terminate).toHaveBeenCalled();
  vi.unstubAllGlobals();
});