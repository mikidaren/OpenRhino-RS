import {savedViewUsesCapturedSun} from "./environmentSync";
import { projectOption, type DesignOption } from "../scenes/options";
import { designMatrix } from "./matrix";
import { MotionPanel } from "./MotionPanel";
import { pivot, timeline, type Motion } from "./motion";
import { movie } from "./movie";
import { skies as environments } from "./RenderSky";
import { MatrixOptions } from "./MatrixOptions";
import { solarAngles, type Solar } from "./solar";
import { study, matrix, styles, type FrameTask } from "./matrix";
import { contactSheet, type Tile, type Layout } from "./sheet";
import { packFixtures, sceneFixtures } from "./fixtures";
import { finishAtlas } from "../materials/mapping";
import { useEffect, useRef, useState } from "react";
import { zipSync } from "three/examples/jsm/libs/fflate.module.js";
import type { Scenes } from "../scenes/useScenes";
import { enabled } from "../scenes/model";
import {weatherAtFrame} from "./weather";
import { currentEnvironment,loadEnvironmentMap } from "../viewport/hdri";
import {
  fullMeshes,
  releaseProjectionCache,
  type Context,
  type ProjectionCache,
} from "../tomoAsset/workspace";
import { Studio, start } from "./studio";
import type { Source } from "./scene";
import type { Atmosphere } from "./atmosphere";
import { PreviewSession, tracePng } from "./trace";
import { participants, pngName, sceneAtmosphere, sceneShot } from "./sequence";
type Props = {
  designs?: DesignOption[];
  active?: DesignOption;
  body?: string;
  solar?: Solar;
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
  {
    studio,
    solar,
    report,
    zh,
    trace,
    width,
    source: original,
    active,
    assets,
    atmosphere,
    spp,
    denoise,
    transparent,
    lights,
  }: Props,
  tasks: FrameTask[],
  layout: Layout | undefined,
  signal: AbortSignal,
  status: (s: string) => void,
  motion?: Motion,
) {
  const base = studio.shot(),
    sky = currentEnvironment();
  // Freeze the linked modelling camera, including its orthographic frustum, for all four times.
  const pane = tasks[0]?.solar && studio.sync ? studio.source() : undefined;
  const linked = pane && { ...pane, camera: pane.camera.clone(), target: pane.target.clone() };
  const canvas = document.createElement("canvas");
  const { clientWidth: w, clientHeight: h } = studio.canvas;
  canvas.style.cssText = `position:fixed;left:-20000px;top:0;width:${w}px;height:${h}px;visibility:hidden`;
  document.body.appendChild(canvas);
  const session = new PreviewSession();
  const batchAssetCache: ProjectionCache = new Map();
  let gpu: Awaited<ReturnType<typeof start>> | undefined;
  let output: Studio | undefined;
  try {
    gpu = await start(canvas);
    signal.throwIfAborted();
    output = new Studio(
      canvas,
      gpu,
      () => linked,
      (err) => {
        throw Error(err);
      },
      studio.atlas,
    );
    cancelAnimationFrame(output.raf);
    output.sync = !!linked;
    output.frameRatio = studio.frameRatio;
    output.style = studio.style;
    output.stroke = studio.stroke;
    output.previewEdges = false;
    const settingsTrace = { session, spp, denoise, transparent, preview: document.createElement("canvas") };
    const files: Record<string, Uint8Array> = {};
    const board: Tile[] = [];
    const frames: Blob[] = [];
    let visibility: string | undefined;
    let previous: Source["furniture"];
    let environment: string | undefined;
    for (const [
      index,
      { view: v, light, style, label, solar: time, shot: pose, option = active },
    ] of tasks.entries()) {
      signal.throwIfAborted();
      output.style = style;
      const source = option ? projectOption(original, option) : original;
      const mode = styles(zh)[style];
      const skyName = light?.name[zh ? 0 : 1];
      const safeNameParts = [v?.name, option?.name, skyName, mode].filter(
        (x): x is string => typeof x === "string" && x.trim().length > 0,
      );
      const name = pngName(index, safeNameParts.length > 0 ? safeNameParts.join(" - ") : `render-${index + 1}`);
      const progress = (percent: number) =>
        status(
          `${index + 1}/${tasks.length} · ${v.name} · ${Math.floor((index * 100 + percent) / tasks.length)}%`,
        );
      progress(0);
      const layers =
        option?.visibility.layers ??
        (enabled(v, "layers") ? v.scene?.layers : source.sceneVisibility?.layers);
      const objects =
        option?.visibility.objects ??
        (enabled(v, "objects") ? v.scene?.objects : source.sceneVisibility?.objects);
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
        furniture = fullMeshes({ ...assets, hidden }, batchAssetCache, option?.assets);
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
      const visible = JSON.stringify([option?.name, layers, objects, meshHidden]);
      if (
        visible !== visibility ||
        previous?.length !== furniture?.length ||
        furniture?.some((mesh, i) => mesh !== previous?.[i])
      ) {
        output.update({ ...source, hidden: meshHidden, sceneVisibility: { layers, objects }, furniture });
        visibility = visible;
        previous = furniture;
      }
      await output.setAtlas(await finishAtlas());
      const chosenEnvironment = light
        ? { sky: light.sky, visible: true }
        : option
          ? option.sky
          : enabled(v, "sky")
            ? (v.scene?.sky ?? v.render ?? sky)
            : sky;
      const env=motion?weatherAtFrame(chosenEnvironment,index,motion.fps):chosenEnvironment;
      const environmentKey=JSON.stringify(env);
      if(environment!==environmentKey){
        const map=await loadEnvironmentMap(env);
        output.sky(map);
        map?.dispose();
        environment=environmentKey;
      }
      signal.throwIfAborted();
      output.visible = env.visible;
      const metres = source.view ? 1 : (assets?.unit ?? 1);
      const tone = option?.atmosphere ?? sceneAtmosphere(v, atmosphere);
      const sun = time ?? (enabled(v, "sun") ? ((savedViewUsesCapturedSun(v.render)||!v.render&&v.scene?.sun)?undefined:v.scene?.sun?.lighting.physicalSun) : solar);
      output.setFixtures(packFixtures(option?.lights ?? sceneFixtures(v, lights ?? [])));
      const shot = pose ? { ...pose } : sceneShot(base, v, w / h);
      if (option) Object.assign(shot, option.exposure,{shadowsEnabled:option.exposure.shadowsEnabled??true});
      if (light) Object.assign(shot, { ev: light.ev, altitude: light.altitude, azimuth: light.azimuth });
      else if (sun && (!option || time)) Object.assign(shot, solarAngles(sun));
      const { eye, target, ...settings } = shot;
      Object.assign(output, settings);
      output.setAtmosphere(light ? { ...tone, ...light.atmosphere } : tone, metres);
      output.camera.position.fromArray(eye);
      output.controls.target.fromArray(target);
      output.controls.update();
      output.dirty = true;
      if (trace) output.draw(performance.now());
      const blob = trace
        ? await tracePng(output.snapshot(width), signal, progress, settingsTrace)
        : await output.png(width, output.frameRatio, signal);
      signal.throwIfAborted();
      if (motion) frames.push(blob);
      else if (layout) {
        const skyTitle = skyName ?? environments.find((e) => e[0] === env.sky)?.[zh ? 1 : 2] ?? env.sky;
        const quality = trace ? spp + " SPP" : zh ? "实时" : "Live";
        const caption = [label ?? skyTitle, mode, Number(shot.mm.toFixed(1)) + " mm", quality].join(
          "   /   ",
        );
        board.push({ png: blob, title: [v.name, option?.name].filter(Boolean).join(" · "), caption });
      } else files[name] = new Uint8Array(await blob.arrayBuffer());
      progress(100);
    }
    signal.throwIfAborted();
    if (layout) status(zh ? "排版中…" : "Composing sheet…");
    const file = motion
      ? await movie(frames, motion, signal, zh, status, report)
      : layout
        ? await contactSheet(board, layout, signal)
        : new Blob([zipSync(files, { level: 0 }).buffer as ArrayBuffer], { type: "application/zip" });
    signal.throwIfAborted();
    const a = document.createElement("a");
    a.href = URL.createObjectURL(file);
    a.download = motion
      ? file.type === "video/webm"
        ? "TOMO.webm"
        : "TOMO-Frames.zip"
      : layout
        ? "TOMO-Sheet.png"
        : "TOMO-Scenes.zip";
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
  const skip = useState<string[]>([]);
  const skies = useState<number[]>([]);
  const modes = useState<number[]>([]);
  const [layout, setLayout] = useState<Layout>("2x2");
  const selected = views.filter((v) => !skip[0].includes(v.id));
  const [names, choose] = useState<string[]>([]);
  const chosen = props.designs?.filter((o) => names.includes(o.name)) ?? [];
  const tasks = designMatrix(matrix(selected, skies[0], modes[0], props.studio.style), chosen);
  const job = useRef<AbortController>();
  const [progress, set] = useState("");
  useEffect(() => () => job.current?.abort(), []);
  async function run(format?: Layout, queue = tasks, motion?: Motion) {
    if (job.current) {
      job.current.abort();
      return;
    }
    const current = new AbortController();
    job.current = current;
    set(zh ? "准备机位…" : "Preparing…");
    try {
      await sequence(props, queue, format, current.signal, set, motion);
    } catch (error) {
      if (!current.signal.aborted) props.report(String(error));
    } finally {
      job.current = undefined;
      set("");
    }
  }
  return (
    <>
      <MatrixOptions {...{ zh, views, skip, skies, modes, layout, setLayout }} busy={!!progress} />
      {!!props.designs?.length && (
        <details>
          <summary>
            {zh ? "机位 × 方案" : "Views × options"} · {selected.length} × {chosen.length}
          </summary>
          {props.designs.map(({ name }) => (
            <label key={name}>
              <input
                type="checkbox"
                disabled={!!progress}
                checked={names.includes(name)}
                onChange={(e) =>
                  choose(e.target.checked ? [...names, name] : names.filter((n) => n !== name))
                }
              />
              {name}
            </label>
          ))}
          <small>{zh ? "勾选天光预设会替换方案天光" : "Selected sky presets override option lighting"}</small>
        </details>
      )}
      <button disabled={!tasks.length && !progress} onClick={() => run()}>
        {progress
          ? zh
            ? "取消批量出图"
            : "Cancel batch"
          : (zh ? "批量出图" : "Batch render") +
            " · " +
            tasks.length +
            " · " +
            (trace ? (zh ? "光追" : "Path") : zh ? "实时" : "Live")}
      </button>
      <button disabled={!tasks.length || !!progress} onClick={() => run(layout)}>
        {zh ? "导出汇报图板" : "Contact sheet"} · PNG
      </button>
      {props.solar && (
        <button
          disabled={!!progress}
          onClick={() => run("2x2", study(props.studio.shot(), props.studio.style, props.solar!, zh))}
        >
          {zh ? "一日日照图板" : "Daylight study"} · PNG
        </button>
      )}
      <MotionPanel
        zh={zh}
        busy={!!progress}
        views={selected.length}
        solar={!!props.solar}
        body={props.body}
        quality={trace ? props.spp + " SPP" : zh ? "实时" : "Live"}
        run={(motion) => {
          const { studio, body, solar } = props;
          const queue = timeline(
            motion,
            studio.shot(),
            studio.style,
            pivot(studio, body),
            selected,
            studio.canvas.clientWidth / studio.canvas.clientHeight,
            solar,
          );
          void run(undefined, queue, motion);
        }}
      />
      <small role="status">
        {progress || (zh ? "按参与漫游的机位顺序导出 PNG 压缩包" : "PNG archive in tour order")}
      </small>
    </>
  );
}
