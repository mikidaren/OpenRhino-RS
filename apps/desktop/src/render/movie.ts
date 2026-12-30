import { zipSync } from "three/examples/jsm/libs/fflate.module.js";
import type { Motion } from "./motion";

export async function movie(
  frames: Blob[],
  motion: Motion,
  signal: AbortSignal,
  zh: boolean,
  status: (s: string) => void,
  report: (s: string) => void,
) {
  const list = Array.isArray(frames) ? frames : [];
  if (list.length === 0) {
    return new Blob([new Uint8Array()], { type: "application/zip" });
  }
  if (motion.webm) {
    try {
      const video = await record(list, motion.fps, signal, (i) =>
        status((zh ? "编码 " : "Encoding ") + i + "/" + frames.length),
      );
      return video;
    } catch {
      signal.throwIfAborted();
      report(zh ? "WebM 编码不可用，已切换到 PNG 序列。" : "WebM unavailable. Exporting a PNG sequence.");
    }
  }
  const files: Record<string, Uint8Array> = {};
  for (const [i, png] of list.entries()) {
    signal.throwIfAborted();
    if (!(png instanceof Blob)) continue;
    files[String(i + 1).padStart(6, "0") + ".png"] = new Uint8Array(await png.arrayBuffer());
  }
  return new Blob([zipSync(files, { level: 0 }).buffer as ArrayBuffer], { type: "application/zip" });
}

// Encode completed frames at playback speed, independent of path tracing time.
async function record(frames: Blob[], fps: number, signal: AbortSignal, progress: (i: number) => void) {
  if (!Array.isArray(frames) || frames.length === 0) throw Error("WebM");
  const mimeType = ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm"].find((type) =>
    typeof MediaRecorder !== "undefined" && typeof MediaRecorder.isTypeSupported === "function" && MediaRecorder.isTypeSupported(type),
  );
  if (!mimeType) throw Error("WebM");
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) throw Error("WebM");
  const draw = async (png: Blob) => {
    const frame = await createImageBitmap(png);
    if (canvas.width !== frame.width || canvas.height !== frame.height) {
      canvas.width = frame.width;
      canvas.height = frame.height;
    }
    ctx.drawImage(frame, 0, 0);
    frame.close();
  };
  if (!(frames[0] instanceof Blob)) throw Error("WebM");
  await draw(frames[0]);
  const stream = canvas.captureStream(0);
  const track = stream.getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
  if (!track) throw Error("WebM");
  try {
    const recorder = new MediaRecorder(stream, { mimeType, videoBitsPerSecond: 12000000 });
    const chunks: Blob[] = [];
    recorder.ondataavailable = (e) => {
      if (e.data.size) chunks.push(e.data);
    };
    let failed = false;
    recorder.onerror = () => {
      failed = true;
    };
    const done = new Promise<void>((resolve) => (recorder.onstop = () => resolve()));
    recorder.start();
    try {
      for (const [i, png] of frames.entries()) {
        signal.throwIfAborted();
        if (failed) throw Error("WebM");
        const start = performance.now();
        if (i) await draw(png);
        track.requestFrame();
        progress(i + 1);
        const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 24;
        await new Promise((r) => setTimeout(r, Math.max(0, 1000 / safeFps - (performance.now() - start))));
      }
    } finally {
      if (recorder.state !== "inactive") recorder.stop();
      await done;
    }
    if (failed || !chunks.length) throw Error("WebM");
    return new Blob(chunks, { type: "video/webm" });
  } finally {
    track.stop();
  }
}
