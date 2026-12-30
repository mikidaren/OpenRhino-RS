import { NativeTrace } from "./nativeTrace";
import { zipSync } from "three/examples/jsm/libs/fflate.module.js";
import { presets, type Atmosphere } from "./atmosphere";
import { tracePng, type TraceInput } from "./trace";
import type { Studio } from "./studio";

const styleFiles = ["Color.png", "Clay.png", "Basswood.png", "Plaster.png"];

export type PackSettings = Readonly<{
  format: string;
  sky: string;
  atmosphere: Readonly<Atmosphere>;
  metresPerUnit: number;
  spp: number;
  denoise: boolean;
  transparent: boolean;
}>;

export type ControlFrame = Readonly<{
  input: Readonly<TraceInput>;
  segments: Float32Array;
  labels: Uint32Array;
  mask?: { tiles: Float32Array; maps: Uint8Array };
  far: number;
  camera: ReturnType<typeof cameraRecord>;
}>;

function cameraRecord(studio: Studio, input: TraceInput, settings: PackSettings) {
  const { params, width, height } = input;
  const { format, atmosphere, sky, ...options } = settings;
  const shot = studio.shot();
  const preset = presets.find(p => p.sky === sky && p.altitude === shot.altitude &&
    p.azimuth === shot.azimuth && p.ev === shot.ev &&
    (Object.keys(atmosphere) as (keyof Atmosphere)[]).every(k => p.atmosphere[k] === atmosphere[k]));
  return {
    schema: "tomo.render-control/1",
    width, height, frame: format || "viewport", ...options,
    projection: studio.current.type, eye: studio.current.position.toArray(),
    forward: Array.from(params.slice(25, 28)),
    inverseViewProjection: Array.from(params.slice(0, 16)),
    convention: "column-major, NDC z 0..1, top-left pixel centre (0.5, 0.5), world Z up",
    normals: "RGB = (XYZ + 1) / 2, view axes right/up/toward camera, black background",
    focalLengthMm: shot.mm, vertical: shot.vertical, focus: shot.focus,
    apertureMm: 0, sourceApertureMm: params[23],
    activeImage: styleFiles[studio.style] ?? styleFiles[0],
    sky, skyVisible: studio.visible, preset: preset?.name[1] ?? "Custom",
    atmosphere: { ...atmosphere }, altitude: shot.altitude, azimuth: shot.azimuth, ev: shot.ev,
  };
}

// Snapshot once on the UI thread. The renderer replaces scene buffers on rebuild.
export function controlFrame(studio: Studio, width: number, settings: PackSettings): ControlFrame {
  const input = studio.snapshot(width);
  return {
    input, camera: cameraRecord(studio, input, settings),
    far: studio.current.position.distanceTo(studio.center) + studio.radius,
    segments: input.edges?.segments ?? studio.scene.segments(), labels: studio.scene.labels, mask: studio.guideMask(),
  };
}

type Files = Record<string, Uint8Array>;
type Progress = (percent: number) => void;

async function guideFiles(frame: ControlFrame, signal: AbortSignal, progress: Progress, session: NativeTrace) {
  signal.throwIfAborted();
  const { segments, labels, mask, far, input: { url, params, width, height, vertices } } = frame;
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    throw new Error("invalid dimensions");
  }
  let worker: Worker | undefined;
  let abort: (() => void) | undefined;
  try {
    worker = new Worker(new URL("./guides.worker.ts", import.meta.url), { type: "module" });
    return await new Promise<Files>((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal.addEventListener("abort", abort, { once: true });
      worker!.onerror = (e: ErrorEvent) => reject(Error(e.message));
      worker!.onmessage = ({ data }) => {
        if (data?.error) reject(Error(data.error));
        else if (data?.files) resolve(data.files);
        else progress(data.percent);
      };
      let done = 0;
      session.run(frame.input, { labels, far, segments }, signal, (first, rows, block) => {
        worker!.postMessage({ width, height, first, rows, block }, [block.buffer]);
        done += rows;
        progress(Math.floor(done * 95 / height));
      }).then(lines => {
        if (signal.aborted) return;
        if (lines) worker!.postMessage({ lines, far }, [lines.buffer]);
        else worker!.postMessage({ segments, labels, mask, far, url, params, width, height, vertices, placements: frame.input.placements });
      }).catch(reject);
    });
  } finally {
    if (abort) signal.removeEventListener("abort", abort);
    worker?.terminate();
  }
}

function archive(files: Files) {
  return new Blob([zipSync(files, { level: 0 })], { type: "application/zip" });
}

export async function captureGuides(frame: ControlFrame, signal: AbortSignal, progress: Progress) {
  const session = new NativeTrace();
  try {
    return archive(await guideFiles(frame, signal, progress, session));
  } finally {
    await session.close();
  }
}

// No editor handle, navigation, writes or downloads. The caller owns the ZIP.
export async function captureRenderControlPack(
  frame: ControlFrame, signal: AbortSignal, progress: Progress = () => {},
): Promise<Blob> {
  const session = new NativeTrace();
  try {
    return await pack(frame, signal, progress, session);
  } finally {
    await session.close();
  }
}

async function pack(frame: ControlFrame, signal: AbortSignal, progress: Progress, session: NativeTrace) {
  const { input, camera } = frame;
  const width = input.width;
  const height = input.height;
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    throw new Error("invalid dimensions");
  }
  const files = await guideFiles(frame, signal, p => progress(Math.floor(p / 5)), session);
  const preview = document.createElement("canvas");
  const styles = [0, 1];
  const extra = input.params?.[28];
  if (Number.isFinite(extra) && Number.isInteger(extra) && extra > 1 && extra < styleFiles.length) {
    styles.push(extra);
  }
  for (const [index, style] of styles.entries()) {
    const name = styleFiles[style];
    if (!name) continue;
    signal.throwIfAborted();
    const params = new Float32Array(29);
    if (input.params) {
      const n = Math.min(input.params.length, 29);
      params.set(input.params.subarray(0, n));
    }
    params[23] = 0; // Pinhole registration with centre-sampled guides.
    params[28] = style;
    const image = await tracePng({ ...input, edges: undefined, params }, signal,
      p => progress(20 + Math.floor((index + p / 100) * 80 / styles.length)),
      { preview, session, spp: camera.spp, transparent: camera.transparent, denoise: camera.denoise });
    files[name] = new Uint8Array(await image.arrayBuffer());
  }
  signal.throwIfAborted();
  files["camera.json"] = new TextEncoder().encode(JSON.stringify(camera, null, 2));
  return archive(files);
}