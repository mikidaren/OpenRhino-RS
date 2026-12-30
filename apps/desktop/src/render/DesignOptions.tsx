import { useState, useEffect, useRef } from "react";
import type { Scenes } from "../scenes/useScenes";
import { captureOption, projectOption, saveOption, type DesignOption } from "../scenes/options";
import {
  fullMeshes,
  releaseProjectionCache,
  type ProjectionCache,
  type Context,
} from "../tomoAsset/workspace";
import { RGBELoader } from "three/examples/jsm/loaders/RGBELoader.js";
import { currentEnvironment } from "../viewport/hdri";
import type { Source } from "./scene";
import { packFixtures } from "./fixtures";
import type { Atmosphere } from "./atmosphere";
import { Studio, start } from "./studio";
import { finishAtlas } from "../materials/mapping";

export function OptionControls({
  zh,
  options,
  assets,
  studio,
  source,
  atmosphere,
  lights,
}: {
  zh: boolean;
  options: Scenes["options"];
  assets?: Context;
  studio: Studio;
  source: Source;
  atmosphere: Atmosphere;
  lights: Scenes["lights"];
}) {
  const { state, change, undo, visibility } = options;
  const { left, right, items } = state;
  const t = (cn: string, en: string) => (zh ? cn : en);
  const [name, setName] = useState("");
  const defaultName = t("方案 ", "Option ") + String.fromCharCode(65 + items.length);
  function save() {
    const { ev, altitude, azimuth } = studio.shot();
    change(
      saveOption(
        state,
        captureOption(source, assets?.w.instances ?? [], {
          name: name.trim() || defaultName,
          atmosphere,
          lights: lights ?? [],
          sky: currentEnvironment(),
          visibility: visibility(),
          exposure: { ev, altitude, azimuth },
        }),
      ),
    );
    setName("");
  }
  return (
    <details className="tr-design">
      <summary>
        {t("设计方案", "Design options")} · {items.length}
      </summary>
      <input
        aria-label={t("方案名称", "Option name")}
        value={name}
        placeholder={defaultName}
        onChange={(e) => setName(e.target.value)}
      />
      <button type="button" disabled={!!left} onClick={save}>
        {items.some((i) => i.name === (name.trim() || defaultName)) ? t("更新", "Update") : t("记录", "Save")}
      </button>
      {items.map((item) => (
        <div key={item.name}>
          <button type="button" aria-pressed={item.name === left} onClick={() => change({ items, left: item.name })}>
            {item.name}
          </button>
          <button
            type="button"
            disabled={!left || item.name === left}
            aria-pressed={item.name === right}
            onClick={() => change({ items, left, right: item.name === right ? undefined : item.name })}
          >
            {t("右屏", "Right")}
          </button>
          <button
            type="button"
            aria-label={t("删除 ", "Remove ") + item.name}
            onClick={() => change({ items: items.filter((o) => o !== item) })}
          >
            ×
          </button>
        </div>
      ))}
      <button type="button" disabled={!left} onClick={() => change({ items })}>
        {t("返回当前设计", "Live design")}
      </button>
      <button type="button" disabled={!undo} onClick={undo}>
        {t("撤销方案操作", "Undo option")}
      </button>
    </details>
  );
}

export function optionAssets(assets: Context, option: DesignOption) {
  const hidden = new Set(assets.hidden);
  for (const [layer, visible] of Object.entries(option.visibility.layers ?? {})) {
    const key = layer.replace(/^tag:/, "");
    if (visible) hidden.delete(key);
    else hidden.add(key);
  }
  return { ...assets, hidden };
}

export function optionSky(studio: Studio, option: DesignOption, fail: (msg: string) => void) {
  let active = true;
  studio.sky();
  if (option.sky.sky)
    new RGBELoader().load(
      import.meta.env.BASE_URL + "hdri/" + option.sky.sky + ".hdr",
      (map) => {
        if (active) studio.sky(map);
        map.dispose();
      },
      undefined,
      (error) => {
        if (active) fail(String(error));
      },
    );
  return () => {
    active = false;
  };
}

export function OptionSplit({
  owner,
  option,
  source,
  assets,
  report,
}: {
  owner: Studio;
  option: DesignOption;
  source: Source;
  assets?: Context;
  report: (s: string) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [split, move] = useState(50);
  const { view, meshes, hidden } = source;
  const error = useRef(report);
  error.current = report;
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const cache: ProjectionCache = new Map();
    let live = true,
      studio: Studio | undefined,
      release: (() => void) | undefined;
    const fail = (s: string) => error.current(s);
    const id = requestAnimationFrame(async () => {
      try {
        const ctx = assets && optionAssets(assets, option);
        if (ctx)
          await Promise.all(
            ctx.w.instances.filter((i) => !ctx.hidden.has(i.layer)).map((i) => ctx.w.load(i.id)),
          );
        const atlas = await finishAtlas();
        if (!live) return;
        const gpu = await start(el);
        if (!live) {
          gpu.free();
          return;
        }
        studio = new Studio(el, gpu, () => undefined, fail, atlas);
        studio.follow = owner;
        studio.update({
          ...projectOption({ view, meshes, hidden }, option),
          furniture: ctx && fullMeshes(ctx, cache, option.assets),
        });
        Object.assign(studio, option.exposure, { visible: option.sky.visible });
        studio.setAtmosphere(option.atmosphere, view ? 1 : (assets?.unit ?? 1));
        studio.setFixtures(packFixtures(option.lights));
        release = optionSky(studio, option, fail);
      } catch (e) {
        if (live) fail(String(e));
      }
    });
    return () => {
      live = false;
      cancelAnimationFrame(id);
      release?.();
      studio?.dispose();
      releaseProjectionCache(cache);
    };
  }, [owner, option, view, meshes, hidden, assets]);
  return (
    <>
      <canvas ref={canvas} className="tr-split-option" style={{ clipPath: "inset(0 0 0 " + split + "%)" }} />
      <input
        aria-label={option.name}
        className="tr-split-handle"
        type="range"
        min="0"
        max="100"
        value={split}
        onChange={(e) => {
          const next = +e.target.value;
          if (Number.isFinite(next)) move(Math.max(0, Math.min(100, next)));
        }}
      />
    </>
  );
}
