import { NativeTrace } from "./nativeTrace";
import { packFixtures, sceneFixtures } from "./fixtures";
import { finishAtlas } from "../materials/mapping";
import { useEffect, useRef, useState } from "react";
import { RGBELoader } from "three/examples/jsm/loaders/RGBELoader.js";
import { zipSync } from "three/examples/jsm/libs/fflate.module.js";
import type { Scenes } from "../scenes/useScenes";
import { enabled } from "../scenes/model";
import { currentEnvironment } from "../viewport/hdri";
import { fullMeshes, releaseProjectionCache, type Context, type ProjectionCache } from "../tomoAsset/workspace";
import { Studio, start } from "./studio";
import type { Source } from "./scene";
import type { Atmosphere } from "./atmosphere";
import { tracePng } from "./trace";
import { participants, pngName, sceneAtmosphere, sceneShot } from "./sequence";
type Props = {
  views: Scenes["views"];
  zh: boolean;
  studio: Studio;
  atmosphere: Atmosphere;
  lights?: Scenes["lights"];
  spp: number;
  denoise: boolean;
  transparent: boolean;
  trace: boolean;
  width: number;
  source: Source;
  assets?: Context;
  report: (error: string) => void;
};

async function sequence(
  { studio, views, trace, width, source, assets, atmosphere, spp, denoise, transparent, lights }: Props,
  signal: AbortSignal,
  status: (s: string) => void,
) {
  const base = studio.shot(),
    sky = currentEnvironment();
  const canvas = document.createElement("canvas");
  const { clientWidth: w, clientHeight: h } = studio.canvas;
  canvas.style.cssText = `position:fixed;left:-20000px;top:0;width:${w}px;height:${h}px;visibility:hidden`;
  document.body.appendChild(canvas);
  const session = new NativeTrace();
  const batchAssetCache: ProjectionCache = new Map();
  let gpu: Awaited<ReturnType<typeof start>> | undefined;
  let output: Studio | undefined;
  try {
    gpu = await start(canvas);
    signal.throwIfAborted();
    output = new Studio(
      canvas,
      gpu,
      () => undefined,
      (err) => {
        throw Error(err);
      },
      studio.atlas,
    );
    cancelAnimationFrame(output.raf);
    output.frameRatio = studio.frameRatio;
    output.style = studio.style;
    output.stroke = studio.stroke;
    output.previewEdges = false;
    const settingsTrace = { session, spp, denoise, transparent, preview: document.createElement("canvas") };
    const files: Record<string, Uint8Array> = {};
    let visibility: string | undefined;
    let previous: Source["furniture"];
    let environment: string | undefined;
    for (const [index, v] of views.entries()) {
      signal.throwIfAborted();
      const name = pngName(index, v.name);
      const progress = (percent: number) => status(`${index + 1}/${views.length} · ${v.name} · ${percent}%`);
      progress(0);
      const layers = enabled(v, "layers") ? v.scene?.layers : source.sceneVisibility?.layers;
      const objects = enabled(v, "objects") ? v.scene?.objects : source.sceneVisibility?.objects;
      let furniture: Source["furniture"];
      if (assets) {
        const hidden = new Set(assets.hidden);
        for (const [layer, visible] of Object.entries(layers ?? {})) {
          const key = layer.startsWith("tag:") ? layer.slice(4) : layer;
          if (visible) hidden.delete(key);
          else hidden.add(key);
        }
        const ids = new Set(assets.w.instances.filter((i) => !hidden.has(i.layer)).map((i) => i.id));
        await Promise.all([...ids].map((id) => assets.w.load(id)));
        if ([...ids].some((id) => !assets.w.models.has(id))) throw Error(assets.w.message);
        furniture = fullMeshes({ ...assets, hidden }, batchAssetCache);
      }
      const meshHidden = source.hidden.slice();
      if (enabled(v, "layers") || enabled(v, "objects")) {
        for (const m of source.meshes) {
          const objVis = objects?.["item:" + m.id] ?? objects?.[m.id];
          const layerVis = m.layer ? (layers?.["tag:" + m.layer] ?? layers?.[m.layer]) : undefined;
          const hidden = layerVis === false || objVis === false;
          if (hidden) {
            if (!meshHidden.includes(m.id)) meshHidden.push(m.id);
          } else if (objVis === true) {
            const idx = meshHidden.indexOf(m.id);
            if (idx >= 0) meshHidden.splice(idx, 1);
          }
        }
      }
      const visible = JSON.stringify([layers, objects, meshHidden]);
      if (visible !== visibility || previous?.length !== furniture?.length ||
          furniture?.some((mesh, i) => mesh !== previous?.[i])) {
        output.update({ ...source, hidden: meshHidden, sceneVisibility: { layers, objects }, furniture });
        visibility = visible;
        previous = furniture;
      }
      await output.setAtlas(await finishAtlas());
      const env = enabled(v, "sky") ? (v.scene?.sky ?? v.render ?? sky) : sky;
      if (environment !== env.sky) {
        const map = env.sky
          ? await new RGBELoader().loadAsync(import.meta.env.BASE_URL + "hdri/" + env.sky + ".hdr")
          : undefined;
        output.sky(map);
        map?.dispose();
        environment = env.sky;
      }
      signal.throwIfAborted();
      output.visible = env.visible;
      const metres = source.view ? 1 : (assets?.unit ?? 1);
      output.setAtmosphere(sceneAtmosphere(v, atmosphere), metres);
      output.setFixtures(packFixtures(sceneFixtures(v, lights ?? [])));
      const shot = sceneShot(base, v, w / h);
      const { eye, target, ...settings } = shot;
      Object.assign(output, settings);
      output.camera.position.fromArray(eye);
      output.controls.target.fromArray(target);
      output.controls.update();
      output.dirty = true;
      if (trace) output.draw(performance.now());
      const blob = trace
        ? await tracePng(output.snapshot(width), signal, progress, settingsTrace)
        : await output.png(width, output.frameRatio, signal);
      files[name] = new Uint8Array(await blob.arrayBuffer());
    }
    signal.throwIfAborted();
    const a = document.createElement("a");
    a.href = URL.createObjectURL(
      new Blob([zipSync(files, { level: 0 }).buffer as ArrayBuffer], { type: "application/zip" }),
    );
    a.download = "TOMO-Scenes.zip";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 30000);
  } finally {
    try {
      await session.close();
    } finally {
      if (output) output.dispose();
      else gpu?.free();
      releaseProjectionCache(batchAssetCache);
      canvas.remove();
    }
  }
}

export function Batch(props: Props) {
  const { zh, trace } = props;
  const views = participants(props.views);
  const job = useRef<AbortController>();
  const [progress, set] = useState("");
  useEffect(() => () => job.current?.abort(), []);
  async function run() {
    if (job.current) {
      job.current.abort();
      return;
    }
    const current = new AbortController();
    job.current = current;
    set(zh ? "准备机位…" : "Preparing…");
    try {
      await sequence({ ...props, views }, current.signal, set);
    } catch (error) {
      if (!current.signal.aborted) props.report(String(error));
    } finally {
      job.current = undefined;
      set("");
    }
  }
  return (
    <>
      <button disabled={!views.length} onClick={run}>
        {progress
          ? zh
            ? "取消批量出图"
            : "Cancel batch"
          : (zh ? "批量出图" : "Batch render") +
            " · " +
            views.length +
            " · " +
            (trace ? (zh ? "光追" : "Path") : zh ? "实时" : "Live")}
      </button>
      <small role="status">
        {progress || (zh ? "按参与漫游的机位顺序导出 PNG 压缩包" : "PNG archive in tour order")}
      </small>
    </>
  );
}
