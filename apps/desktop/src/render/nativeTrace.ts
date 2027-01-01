import { invoke, isTauri } from "@tauri-apps/api/core";
import { detailLayers, type DetailLayers } from "../materials/detailLayers";
import type { TraceInput } from "./trace";

type Color = { spp: number; denoise: boolean; transparent: boolean };
type Guides = { labels: Uint32Array; far: number; segments: Float32Array };
type Pass = Color | Guides;
const empty = new Uint8Array();

// TR01. All lengths are byte lengths, including Float32 and Uint32 views.
export function renderPacket(id: number, input: TraceInput, pass: Pass, upload: boolean, detail?: DetailLayers, reuseSky = false) {
  const color = "spp" in pass;
  const { params, grading, fixtures, sky, vertices, placements, tiles, emission, atlas } = input;
  const arrays = [
    params,
    grading,
    fixtures,
    reuseSky ? empty : sky,
    color ? empty : pass.labels,
    color ? (input.edges?.segments ?? empty) : pass.segments,
  ];
  const scene = upload
    ? [vertices, placements ?? empty, tiles, emission, atlas, detail?.layers ?? empty, detail?.settings ?? empty]
    : [];
  const size = [...arrays, ...scene].reduce((n, a) => n + 4 + a.byteLength, upload ? 32 : 28);
  const bytes = new Uint8Array(size);
  const view = new DataView(bytes.buffer);
  bytes.set([84, 82, 48, 49]);
  view.setUint32(4, id, true);
  view.setUint32(8, Number(upload) | (color && pass.transparent ? 2 : 0) | (color && pass.denoise ? 4 : 0) | (color && input.shadowsEnabled===false ? 8 : 0), true);
  view.setUint32(12, color ? pass.spp : 0, true);
  view.setUint32(16, input.stride, true);
  view.setFloat32(20, color ? 0 : pass.far, true);
  view.setFloat32(24, color ? (input.edges?.stroke.width ?? 0) : 1, true);
  let offset = 28;
  function append(a: ArrayBufferView) {
    view.setUint32(offset, a.byteLength, true);
    bytes.set(new Uint8Array(a.buffer, a.byteOffset, a.byteLength), offset + 4);
    offset += 4 + a.byteLength;
  }
  arrays.forEach(append);
  if (upload) {
    view.setUint32(offset, input.assetBase, true);
    offset += 4;
    scene.forEach(append);
  }
  return bytes;
}

type Strip = (first: number, rows: number, bytes: Uint8Array<ArrayBuffer>) => void;

export function sameGeometry(a: TraceInput, b: TraceInput) {
  return a.vertices === b.vertices && a.tiles === b.tiles && a.placements === b.placements &&
    a.atlas === b.atlas && a.emission === b.emission && a.assetBase === b.assetBase;
}

export class NativeTrace {
  private previous?: TraceInput;
  private id?: number;
  private unavailable = false;

  async close() {
    const id = this.id;
    this.id = undefined;
    this.previous = undefined;
    if (id !== undefined) await invoke("render_trace_close", { id }).catch(() => {});
  }

  // A batch and a control pack each own a session. Studio replaces these
  // arrays when scene content changes. Only changes to the environment resend its pixels.
  async run(input: TraceInput, pass: Pass, signal: AbortSignal, strip: Strip) {
    if (!isTauri() || this.unavailable) return;
    signal.throwIfAborted();
    const prior = this.previous;
    const upload = !prior || !sameGeometry(prior, input);
    const abort = () => void this.close();
    let started = false;
    try {
      const detail = upload ? await detailLayers(input.tiles) : undefined;
      signal.throwIfAborted();
      const id = (this.id ??= crypto.getRandomValues(new Uint32Array(1))[0]);
      const reuseSky = !upload && prior.sky === input.sky && prior.stride === input.stride;
      await invoke("render_trace_start", renderPacket(id, input, pass, upload, detail, reuseSky));
      started = true;
      signal.throwIfAborted();
      signal.addEventListener("abort", abort, { once: true });
      let completed = 0;
      for (;;) {
        const data = await invoke<ArrayBuffer>("render_trace_next", { id });
        signal.throwIfAborted();
        if (!(data instanceof ArrayBuffer) || data.byteLength < 8) {
          throw Error("Malformed native trace strip");
        }
        const view = new DataView(data);
        const first = view.getUint32(0, true);
        const rows = view.getUint32(4, true);
        const bytes = new Uint8Array(data, 8);
        if (!rows) {
          if (completed !== input.height) throw Error("Incomplete native frame");
          this.previous = { ...input };
          return bytes;
        }
        strip(first, rows, bytes);
        completed += rows;
      }
    } catch {
      await this.close();
      signal.throwIfAborted();
      if (!started) this.unavailable = true;
    } finally {
      signal.removeEventListener("abort", abort);
    }
  }
}
