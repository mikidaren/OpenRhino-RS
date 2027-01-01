import {savedViewUsesCapturedSun} from "../render/environmentSync";
import type { OptionState, Selection } from "./options";
import { useState, useRef, useEffect, useMemo, type MutableRefObject } from "react";
import type { Tomo3DNamedView as View, RenderViewSettings } from "../core/projectIO";
import type { CameraSource } from "../render/studio";
import type { CameraPreset } from "../types/blueprint";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { collectWorkspaceLayers } from "../app/workspaceLayers";
import { currentEnvironment, restoreEnvironment } from "../viewport/hdri";
import { type Key, keys, type SceneData, type Visibility, enabled, nextView, reorder, differences } from "./model";
import { pose, flight, thumbnail } from "./travel";

type RenderPort = {
  linked: boolean;
  single: boolean;
  capture: () => Pick<View, "position" | "target"> & {
    render: RenderViewSettings;
    environment?:SceneData["sky"];
    quality: boolean;
    atmosphere: SceneData["atmosphere"];
    canvas: HTMLCanvasElement;
  };
  apply: (v: View, duration: number) => void;
  stop: () => void;
};
type Inputs = {
  views: View[];
  persist: (views: View[]) => void;
  zh: boolean;
  session: unknown;
  camera: MutableRefObject<CameraSource | null>;
  host: MutableRefObject<HTMLElement | null>;
  preset: (p: CameraPreset) => void;
  open: () => void;
  capture: () => Partial<SceneData>;
  apply: (s: SceneData) => void;
  graph: KernelReadProjectionV2["documentGraph"];
  layers: ReturnType<typeof collectWorkspaceLayers>;
  meshes: string[];
  curves: string[];
};
const prefKey = "tomo.scene.preferences";
const defaults = { duration: 1.5, dwell: 1, loop: false, motion: true, cards: true, mask: keys };
export type Scenes = ReturnType<typeof useScenes>;
export function useScenes(o: Inputs) {
  const { views, zh, graph } = o;
  const [prefs, setPrefs] = useState<typeof defaults>(() => {
    try {
      const parsed = JSON.parse(localStorage.getItem(prefKey) ?? "{}");
      return { ...defaults, ...(parsed && typeof parsed === "object" ? parsed : {}) };
    } catch {
      return { ...defaults };
    }
  });
  function prefer(p: Partial<typeof prefs>) {
    const next = { ...prefs, ...p };
    setPrefs(next);
    try {
      localStorage.setItem(prefKey, JSON.stringify(next));
    } catch {
      // ignore storage failures
    }
  }
  const [active, select] = useState("");
  const [playing, play] = useState(false);
  const [visibility, setVisibility] = useState<Visibility>();
  const render = useRef<RenderPort | null>(null);
  const lastRender = useRef(false);
  const timer = useRef(0),
    frame = useRef(0);
  const history = useRef({ past: [] as View[][], future: [] as View[][], current: views });
  const live = useRef({ views, visit, prefs });
  live.current = { views, visit, prefs };
  function stop() {
    cancelAnimationFrame(frame.current);
    clearTimeout(timer.current);
    render.current?.stop();
    play(false);
  }
  useEffect(() => {
    function interrupt(e: Event) {
      if (
        e.target instanceof HTMLCanvasElement &&
        (o.host.current?.contains(e.target) || e.target.closest(".tr-view"))
      )
        stop();
    }
    window.addEventListener("pointerdown", interrupt, true);
    window.addEventListener("wheel", interrupt, true);
    return () => {
      cancelAnimationFrame(frame.current);
      clearTimeout(timer.current);
      window.removeEventListener("pointerdown", interrupt, true);
      window.removeEventListener("wheel", interrupt, true);
    };
  }, []);
  useEffect(() => {
    stop();
    select("");
    setVisibility(undefined);
    history.current = { past: [], future: [], current: views };
  }, [o.session]);
  useEffect(() => {
    if (history.current.current !== views) {
      stop();
      select("");
      history.current = { past: [], future: [], current: views };
    }
  }, [views]);
  function commit(list: View[]) {
    history.current.current = list;
    o.persist(list);
  }
  function edit(list: View[]) {
    const h = history.current;
    h.past = [...h.past.slice(-39), h.current];
    h.future = [];
    commit(list);
  }
  function undo(redo = false) {
    const h = history.current,
      next = (redo ? h.future : h.past).pop();
    if (next) {
      stop();
      (redo ? h.past : h.future).push(h.current);
      commit(next);
    }
  }
  const [selection, preview] = useState<Selection>({});
  const [past, remember] = useState<OptionState[]>([]);
  useEffect(() => { preview({}); remember([]); }, [o.session]);
  const optionState: OptionState = { ...selection, items: o.capture().sun?.lighting.designOptions ?? [] };
  function setOptionState(next: OptionState, undo = false) {
    remember(prev => undo ? prev.slice(0,-1) : [...prev.slice(-19), optionState]);
    preview({left:next.left, right:next.right});
    if (optionState.items !== next.items) {
      const sun = o.capture().sun!;
      o.apply({mask:["sun"],sun:{...sun,lighting:{...sun.lighting,designOptions:next.items}}});
    }
  }
  const current = views.find((v) => v.id === active);
  function patch(v: View, data: Partial<SceneData>, name = v.name) {
    const scene = { mask: keys.filter((k) => enabled(v, k)), ...v.scene, ...data };
    edit(views.map((x) => (x.id === v.id ? { ...x, name, scene } : x)));
  }
  function remove(id: string) {
    stop();
    edit(views.filter((v) => v.id !== id));
    if (id === active) select("");
  }
  function duplicate(v: View) {
    const next = views.slice(),
      copy = { ...v, id: crypto.randomUUID(), createdAt: Date.now(), name: v.name + (zh ? " 副本" : " copy") };
    next.splice(views.indexOf(v) + 1, 0, copy);
    edit(next);
    select(copy.id);
  }
  function move(v: View, index: number) {
    edit(reorder(views, v.id, index));
  }
  const hidden = useMemo(() => {
    const meshes = new Set(o.meshes),
      curves = new Set(o.curves);
    if (!visibility) return { meshes: o.meshes, curves: o.curves };
    for (const layer of o.layers) {
      const visible = visibility.layers?.["tag:" + layer.name] ?? !layer.layerHidden;
      for (const [ids, set] of [
        [layer.meshIds, meshes],
        [layer.curveIds, curves],
      ] as const)
        for (const id of ids) {
          const show = visibility.objects?.["item:" + id] ?? (!set.has(id) || !!layer.layerHidden);
          if (show && visible) set.delete(id);
          else set.add(id);
        }
    }
    return { meshes: [...meshes], curves: [...curves] };
  }, [visibility, o.layers, o.meshes, o.curves]);
  function documentVisibility() {
    const layers: Record<string, boolean> = {},
      objects: Record<string, boolean> = {};
    const hiddenIds = new Set([...o.meshes, ...o.curves]);
    for (const l of o.layers) {
      layers["tag:" + l.name] = !l.layerHidden;
      for (const id of [...l.meshIds, ...l.curveIds])
        objects["item:" + id] = !hiddenIds.has(id) || !!l.layerHidden;
    }
    if (graph?.status === "ready") {
      for (const l of graph.layers) layers[l.id] = l.visible;
      for (const r of [...graph.objects, ...graph.instances]) objects[r.id] = r.mode !== "hidden";
    }
    return { layers, objects };
  }
  function snapshot() {
    const { layers, objects } = documentVisibility();
    return { layers: { ...layers, ...visibility?.layers }, objects: { ...objects, ...visibility?.objects } };
  }
  function layerKeys(name: string) {
    const native = graph?.status === "ready" && graph.layers.find((x) => x.name === name);
    return native ? [native.id, "tag:" + name] : ["tag:" + name];
  }
  function layerVisible(name: string, base: boolean) {
    return (
      layerKeys(name)
        .map((k) => visibility?.layers?.[k])
        .find((v) => v !== undefined) ?? base
    );
  }
  function clearLayer(name: string) {
    const ids = layerKeys(name);
    if (!ids.some((id) => visibility?.layers?.[id] !== undefined)) return false;
    const layers = { ...visibility?.layers };
    for (const id of ids) delete layers[id];
    setVisibility({ ...visibility, layers });
    return true;
  }
  function save(name?: string, fromRender = lastRender.current, old?: View) {
    stop();
    const port = render.current;
    const independent = Boolean(port && (port.single || (fromRender && !port.linked)));
    const pane = o.camera.current?.();
    const shot = port?.capture();
    if (!independent && !pane) return;
    if (independent && !shot) return;
    const model = !independent && pane ? pose(pane) : undefined;
    const src = independent ? shot!.canvas : o.host.current?.querySelector("canvas");
    const image = src && src.width ? thumbnail(src) : undefined;
    const mask = old?.scene?.mask ?? prefs.mask;
    const { folder, description, excluded } = old?.scene ?? {};
    const scene: SceneData = {
      ...o.capture(),
      ...snapshot(),
      sky: independent&&shot?.environment?shot.environment:currentEnvironment(),
      quality: shot?.quality,
      atmosphere: shot?.atmosphere ?? old?.scene?.atmosphere,
      mask,
      folder,
      description,
      excluded,
      preset: model?.preset ?? "perspective",
      height: model?.height,
      fov: model?.fov,
    };
    // The option library belongs to the project, never to a camera.
    if (scene.sun) scene.sun = {...scene.sun,lighting:{...scene.sun.lighting,designOptions:undefined,
      // A captured or modeling-only solar direction is not a saved edit to
      // the separate right-panel physical site configuration.
      physicalSun: !shot||savedViewUsesCapturedSun(shot.render)?undefined:scene.sun.lighting.physicalSun}};
    const id = old?.id ?? crypto.randomUUID();
    const view: View = {
      id,
      name: old?.name ?? (name || (zh ? "场景 " : "Scene ") + (views.length + 1)),
      createdAt: old?.createdAt ?? Date.now(),
      position: (model ?? shot!).position,
      target: (model ?? shot!).target,
      scene,
      render: shot?.render ?? old?.render,
    };
    edit(old ? views.map((x) => (x === old ? view : x)) : [...views, view]);
    select(id);
    if (image)
      image.toBlob(
        (blob) => {
          if (!blob) return;
          const reader = new FileReader();
          reader.onload = () => {
            if (history.current.current.some((x) => x.id === id)) {
              const next = history.current.current.map((x) =>
                x.id === id ? { ...x, scene: { ...(x.scene ?? scene), thumbnail: String(reader.result) } } : x,
              );
              commit(next);
            }
          };
          reader.readAsDataURL(blob);
        },
        "image/jpeg",
        0.76,
      );
  }
  function visit(v: View, auto = false, direct = false) {
    stop();
    select(v.id);
    play(auto);
    const port = render.current;
    const renderOnly = Boolean(port && (port.single || (direct && !port.linked)));
    const ms = prefs.motion ? prefs.duration * 1000 : 0;
    const camera = enabled(v, "camera");
    if (port && (renderOnly || port.linked)) port.apply(v, ms);
    const finish = () => {
      const s = v.scene;
      const skySource = s?.sky ?? v.render;
      if (enabled(v, "sky") && skySource) restoreEnvironment(skySource);
      if (s) {
        o.apply(s.sun ? {...s, sun:{...s.sun,lighting:{...s.sun.lighting,
          designOptions:o.capture().sun?.lighting.designOptions,
          physicalSun: !v.render||savedViewUsesCapturedSun(v.render)?o.capture().sun?.lighting.physicalSun:s.sun.lighting.physicalSun}}} : s);
        if (enabled(v, "layers") || enabled(v, "objects")) {
          const base = documentVisibility();
          setVisibility((prev) => {
            const layers = enabled(v, "layers") ? differences(s.layers, base.layers) : prev?.layers;
            const objects = enabled(v, "objects") ? differences(s.objects, base.objects) : prev?.objects;
            return layers || objects ? { layers, objects } : undefined;
          });
        }
      }
      if (auto)
        timer.current = window.setTimeout(() => {
          const l = live.current,
            next = nextView(l.views, v.id, l.prefs.loop);
          if (next) l.visit(next, true, direct);
          else play(false);
        }, prefs.dwell * 1000);
    };
    const pane = o.camera.current?.();
    const dest = v.scene?.preset ?? "perspective";
    if (!camera || renderOnly || !pane) {
      timer.current = window.setTimeout(finish, camera && renderOnly ? ms : 0);
      return;
    }
    const destPane = o.camera.current ? o.camera.current(dest) : undefined;
    const start = pose(pane);
    const step = flight(start, v, destPane ?? pane);
    o.preset(dest);
    const begin = performance.now();
    const tick = (now: number) => {
      const t = ms ? (now - begin) / ms : 1;
      step(t);
      if (t >= 1) finish();
      else frame.current = requestAnimationFrame(tick);
    };
    frame.current = requestAnimationFrame(tick);
  }
  function toggle() {
    if (playing) {
      stop();
      return;
    }
    const first = current && !current.scene?.excluded ? current : nextView(views, "", false);
    if (first) visit(first, true);
  }
  function mask(k: Key) {
    const before = current ? keys.filter((key) => enabled(current, key)) : prefs.mask;
    const mask = keys.filter((x) => (x === k ? !before.includes(k) : before.includes(x)));
    prefer({ mask });
    if (current) patch(current, { mask });
  }
  return {
    views,
    options: {state:optionState, change:setOptionState, visibility:snapshot,
      undo:past.length ? () => setOptionState(past[past.length-1],true) : undefined},
    current,
    zh,
    open: o.open,
    select,
    playing,
    toggle,
    save,
    visit,
    patch,
    remove,
    move,
    duplicate,
    mask,
    undo,
    canUndo: !!history.current.past.length,
    canRedo: !!history.current.future.length,
    prefs,
    prefer,
    render,
    solar: o.capture().sun?.lighting?.physicalSun,
    setSolar(physicalSun?: import("../render/solar").Solar) {
      const sun = o.capture().sun;
      if (!sun) return;
      o.apply({ mask: ["sun"], sun: { ...sun, lighting: { ...sun.lighting, physicalSun } } });
    },
    lights: o.capture().lights,
    setLights: (lights: NonNullable<SceneData["lights"]>) => o.apply({ mask: ["lights"], lights }),
    lastRender,
    visibility,
    hidden,
    layerVisible,
    clearLayer,
  };
}
