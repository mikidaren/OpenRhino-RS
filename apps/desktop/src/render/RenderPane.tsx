import {OptionControls,OptionSplit,optionAssets,optionSky} from "./DesignOptions";
import {projectOption} from "../scenes/options";
import {releaseProjectionCache,type ProjectionCache} from "../tomoAsset/workspace";
import { Comparison } from "./Comparison";
import { remember, type StillRecord } from "./history";
import { useLightEditor } from "./LightEditor";
import { packFixtures } from "./fixtures";
import { useSurfaceRuler } from "./SurfaceRuler";
import { RegionBox, meter, type Region } from "./Region";
import { PreviewSession } from "./trace";
import { neutral, type Atmosphere } from "./atmosphere";
import { AtmospherePanel } from "./AtmospherePanel";
import {FinishEditor} from "../tomoAsset/FinishEditor";
import {fullMeshes,type Context} from "../tomoAsset/workspace";
import { sceneAtmosphere } from "./sequence";
import { SolarPanel } from "./SolarPanel";
import {EmbeddedWeatherControls} from "./WeatherPanel";
import { resolveRenderEnvironment, savedViewUsesCapturedSun, type RenderSun, type ViewportSun } from "./environmentSync";
import { Batch } from "./Batch";
import { liveDetailMaps } from "../materials/liveDetail";
import { finishAtlas } from "../materials/mapping";
import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { RenderSky } from "./RenderSky";
import { useHdri, setHdri, currentEnvironment } from "../viewport/hdri";
import { readFinish, type useNativeMaterials } from "../app/nativeMaterials";
import {SafeFrame,Output} from "./Output";
import {aspectOf} from "./frame";
import { MaterialLibrary } from "../materials/MaterialLibrary";
import { Studio, start, prepareRenderer, type CameraSource } from "./studio";
import type { Source, Hit } from "./scene";
import "./render.css";
import { RenderNumber } from "./RenderNumber";
import { tracePng } from "./trace";

import { Presentation } from "./Presentation";
import type { Scenes } from "../scenes/useScenes";
import { enabled } from "../scenes/model";
export type RenderMenuCommandKind = "render" | "preview" | "window" | "safeFrame" | "safeFrameSettings" | "raytraced";
type Props = Source & {
  assetContext?:Context;
  scenes: Scenes;
  zh: boolean;
  split: boolean;
  viewportSun: ViewportSun;
  camera: MutableRefObject<CameraSource | null>;
  api: ReturnType<typeof useNativeMaterials>;
  layout: (mode: "split" | "viewport", render: boolean) => void;
  menuCommand?: { id: number; kind: RenderMenuCommandKind };
};
const defaults = { mm: 35, ev: -0.5, altitude: 37, azimuth: -128, vertical: false, aperture: 0, focus: 10, shadowsEnabled: true };
// Warm the module without opening a surface or starting any render loop.
export const warmRenderModule = () => prepareRenderer();
export default function RenderPane({
  assetContext,scenes,
  sceneVisibility,
  zh,
  split,
  viewportSun,
  camera,
  layout,
  view,
  meshes,
  hidden,
  api,
  menuCommand,
}: Props) {
  const t = (cn: string, en: string) => (zh ? cn : en);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [studio, ready] = useState<Studio>();
  const [error, fail] = useState("");
  const [sync, link] = useState(true);
  const [firstFrame, rendered] = useState(false);
  const [materialsReady, prepared] = useState(false);
  const [walk, walking] = useState(false);
  const [height, eye] = useState(1.65);
  useEffect(() => {
    if (!studio) return;
    studio.walking = walk;
    if (!walk) return;
    studio.walk(height);
    const key = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      if (k === "escape") walking(false);
      if (!["w", "a", "s", "d"].includes(k) || e.ctrlKey || e.metaKey) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.type === "keydown") studio.keys.add(k);
      else studio.keys.delete(k);
    };
    const clear = () => studio.keys.clear();
    window.addEventListener("keydown", key, true);
    window.addEventListener("keyup", key, true);
    window.addEventListener("blur", clear);
    return () => {
      clear();
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("keyup", key, true);
      window.removeEventListener("blur", clear);
    };
  }, [walk, height, studio]);
  const [panel, show] = useState<"light" | "camera" | "material" | null>(null);
  const [asset,selectAsset]=useState<{asset:string;zone:number;id:string}>();
  const [hit, select] = useState<Hit>();
  const [scope, applyTo] = useState("shared");
  const [atmosphere, grade] = useState<Atmosphere>(neutral);
  const metres = view ? 1 : (assetContext?.unit ?? 1);
  const { solar, setSolar } = scenes;
  const [params, set] = useState(defaults);
  // Recalled shots are explicit frozen angles, not edits to the user's independent manual or physical site preferences.
  const [capturedSun,setCapturedSun]=useState<RenderSun>();
  const [width, size] = useState(1920);
  const down = useRef([0, 0]);

  const { views, render, lights } = scenes;
  const options = scenes.options.state;
  const left = options.items.find(o => o.name === options.left);
  const right = options.items.find(o => o.name === options.right);
  const linked=split&&sync;
  // A saved design can override materials/exposure, but linked environmental
  // direction, shadow switch and live sky always follow the modeling viewport.
  const savedSky=linked?undefined:left;
  const { sky, map, visible,weatherStatus } = useHdri(!savedSky);
  const effectiveSun=resolveRenderEnvironment(linked,viewportSun,capturedSun??params,capturedSun?undefined:solar,left?.exposure);
  const effectiveSky=savedSky?.sky??{sky,visible};
  const fixtures = useLightEditor({ zh, lights: lights ?? [], setLights: scenes.setLights,
    documentId: view?.documentId, active: panel === "light" });
  useEffect(() => { if (fixtures.picking) walking(false); }, [fixtures.picking]);
  useEffect(() => studio?.setFixtures(packFixtures(left?.lights ?? lights ?? [])), [studio, lights, left]);
  useEffect(() => {
    const el = canvas.current!;
    let live = true,
      instance: Studio | undefined;
    // StrictMode replays effects; only the mounted host may acquire this canvas.
    const id = requestAnimationFrame(() => {
      // Material decoding may run in parallel with device/pipeline setup. The
      // first genuinely untextured frame does not depend on either atlas.
      void Promise.all([finishAtlas(), liveDetailMaps()]).catch(e => { if (live) fail(String(e)); });
      return start(el, true)
        .then(gpu => {
          if (!live) {
            gpu.free();
            return;
          }
          try {
            instance = new Studio(el, gpu, () => camera.current?.(), message => { if (live) fail(message); }, new Uint8Array(), true, () => {
              if (live) rendered(true);
            });
          } catch (error) {
            gpu.free();
            throw error;
          }
          ready(instance);
        })
        .catch((e) => { if (live) fail(String(e)); });
    });
    return () => {
      live = false;
      cancelAnimationFrame(id);
      instance?.dispose();
    };
  }, [camera]);
  useEffect(
    () => {
      if(!studio)return;
      const cache: ProjectionCache = new Map();
      const ctx = assetContext && left ? optionAssets(assetContext, left) : assetContext;
      let last:unknown, loaded=0, live=true;
      const update=()=>{
        const w=ctx?.w;
        if(w&&last===w.instances&&loaded===w.models.size)return;
        if(w&&w.instances.some(i=>!ctx!.hidden.has(i.layer)&&!w.models.has(i.id))){
          for(const i of w.instances)if(!ctx!.hidden.has(i.layer))void w.load(i.id);
        }
        if(w)selectAsset(old=>old&&w.instances.some(i=>i.key===old.asset&&i.id===old.id)?old:undefined);
        loaded=w?.models.size??0;
        last=w?.instances;
        const source = {view, meshes, hidden, sceneVisibility};
        studio.update({...left ? projectOption(source,left) : source,
          furniture:ctx && fullMeshes(ctx,left ? cache : undefined,left?.assets)});
        const request = finishAtlas();
        request.then(data => {
          if (live && request === finishAtlas()) return studio.setAtlas(data).then(loaded => { if (live && loaded) prepared(true); });
        }).catch(e => { if (live) fail(String(e)); });
      };
      update();
      const unsubscribe = assetContext?.w.subscribe(update);
      return () => { live = false; unsubscribe?.(); releaseProjectionCache(cache); };
    },
    [studio, view, meshes, hidden, sceneVisibility,assetContext,left],
  );
  useEffect(() => {
    select(undefined);
    selectAsset(undefined);
    show((old) => (old === "material" ? null : old));
  }, [view]);
  useEffect(() => {
    if(studio&&savedSky)return optionSky(studio,savedSky,fail);
  }, [studio,savedSky]);
  useEffect(()=>{if(!savedSky&&(map||(!sky&&!weatherStatus)))studio?.sky(map);},[studio,map,savedSky,sky,!!weatherStatus]);
  useEffect(() => {
    if (!studio) return;
    Object.assign(studio, {...params,...left?.exposure,...effectiveSun,sync:linked,visible:effectiveSky.visible,dirty:true});
    studio.setAtmosphere(left?.atmosphere ?? atmosphere, metres);
  }, [studio, params, effectiveSky.visible, linked, effectiveSun.altitude,effectiveSun.azimuth,effectiveSun.shadowsEnabled, atmosphere, metres, left]);
  const [format,frame]=useState("");
  useEffect(() => {
    if (studio) studio.frameRatio = aspectOf(format);
  }, [studio, format]);
  const [spp,samples]=useState(64);
  const [transparent, setTransparent] = useState(false);
  const [denoise,filter]=useState(true);
  const preview=useRef<HTMLCanvasElement>(null);
  const [trace, setTrace] = useState(false);
  useEffect(() => {
    if (!studio || !firstFrame || !materialsReady) return;
    render.current = {
      linked: split && sync,
      single: !split,
      capture() {
        const { eye: position, target, ...settings } = studio.shot();
        studio.dirty = true;
        studio.draw(performance.now());
        return {
          position,
          target,
          render: { ...settings, sky:effectiveSky.sky, visible:effectiveSky.visible, sunSource:linked?"viewport":savedSky?"option":solar&&!capturedSun?"physical":"manual" },
          environment: savedSky?.sky??currentEnvironment(),
          quality: trace,
          atmosphere,
          canvas: canvas.current!,
        };
      },
      stop() {
        if (studio.transition) {
          const lens = studio.transition.lens;
          Object.assign(studio, lens);
          set((old) => ({ ...old, mm: lens.mm, ev: lens.ev }));
          studio.transition = undefined;
        }
      },
      apply(v, duration) {
        const r = v.render;
        const next = { ...params };
        grade(sceneAtmosphere(v, atmosphere));
        if (enabled(v, "quality") && v.scene?.quality !== undefined) setTrace(v.scene.quality);
        if (r && enabled(v, "render")) Object.assign(next, { ev: r.ev, focus: r.focus, aperture: r.aperture });
        if (r && enabled(v, "sun")&&!linked) {
          const saved={altitude:r.altitude,azimuth:r.azimuth,shadowsEnabled:r.shadowsEnabled??true};
          if(savedViewUsesCapturedSun(r))setCapturedSun(saved);
          else {setCapturedSun(undefined);Object.assign(next,saved);}
        }
        if (enabled(v, "camera")) {
          walking(false);
          if (r) Object.assign(next, { mm: r.mm, vertical: r.vertical });
          if (v.scene?.fov) next.mm = 17.5 / (Math.tan((v.scene.fov * Math.PI) / 360) * studio.output.aspect);
          if (!studio.sync) studio.recall({ eye: v.position, target: v.target, ...next }, duration);
        }
        set(next);
      },
    };
    return () => {
      render.current = null;
    };
  }, [studio, firstFrame, materialsReady, render, atmosphere, params, sync, split, effectiveSky.sky,effectiveSky.visible,savedSky,capturedSun,solar, trace]);
  const [percent, progress] = useState<number | null>(null);
  const [history, record] = useState<StillRecord[]>([]);
  const [compare, comparing] = useState(false);
  const [region, selectRegion] = useState<Region>();
  const [drawing, drawRegion] = useState(false);
  const lastMenuCommand = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!menuCommand || lastMenuCommand.current === menuCommand.id) return;
    lastMenuCommand.current = menuCommand.id;
    switch (menuCommand.kind) {
      case "raytraced":
        setTrace(true);
        show("camera");
        break;
      case "preview":
        setTrace(false);
        break;
      case "window":
        show("camera");
        if (history.some((h) => h.trace)) {
          walking(false);
          drawRegion(true);
        } else {
          setTrace(true);
          api.report(t("请先出一次光追整图，再使用框选渲染窗口", "Render a full path-traced still first before selecting a render window."));
        }
        break;
      case "safeFrame":
        frame((old) => (old ? "" : "16:9"));
        show("camera");
        break;
      case "safeFrameSettings":
        show("camera");
        break;
      case "render":
        break;
    }
  }, [menuCommand, history, api, zh]);
  const [session] = useState(() => new PreviewSession());
  useEffect(() => {
    selectRegion(undefined);
    drawRegion(false);
    return () => { job.current?.abort(); void session.close(); };
  }, [session, view?.documentId, format, width, trace]);
  const serial = useRef(0);
  const job = useRef<AbortController>();
  useEffect(() => {
    record([]);
    comparing(false);
    return () => job.current?.abort();
  }, [view?.documentId]);
  async function download() {
    if (job.current) {
      job.current.abort();
      return;
    }
    const current = new AbortController();
    try {
      job.current = current;
      if (trace) {
        progress(0);
      }
      await studio!.setAtlas(await finishAtlas());
      const ratio=aspectOf(format);
      current.signal.throwIfAborted();
      const input = trace ? studio!.snapshot(width,ratio) : undefined;
      const projection = input && JSON.stringify([width,input.height,transparent,...input.params.slice(0,16)]);
      const base = history.find(h => h.projection === projection && h.trace);
      if (trace && region && !base) {
        api.report(t("机位或画幅已变，请清除框选并先出整图", "Camera or frame changed. Clear region and render a full still."));
        return;
      }
      const patch = base && region ? {region, base: base.png} : undefined;
      const image = input
        ? tracePng(input, current.signal, progress,{patch,session,spp,denoise,transparent,preview:preview.current!})
        : studio!.png(width,ratio,current.signal);
      const frame = {
        projection, id: ++serial.current, documentId: view?.documentId, revision: view?.revision,
        visibility: structuredClone(sceneVisibility), hidden: [...hidden],
        camera: studio!.shot(), format, sky, trace, atmosphere: { ...atmosphere },
        matrix: studio!.current.projectionMatrix.clone().multiply(studio!.current.matrixWorldInverse).toArray(),
        style: studio!.style, stroke: studio!.stroke,
      };
      const blob = await image;
      if (current.signal.aborted) return;
      record(old => remember(old, { ...frame, png: blob }));
      const a = document.createElement("a");
      a.download = trace ? "TOMO-Path.png" : "TOMO-Render.png";
      a.href = URL.createObjectURL(blob);
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
    } catch (e) {
      if (!current.signal.aborted) api.report(String(e));
    } finally {
      if (job.current === current) {
        job.current = undefined;
        progress(null);
      }
    }
  }
  const slider = (
    label: string,
    k: "mm" | "focus" | "aperture" | "ev" | "altitude" | "azimuth",
    min: number,
    max: number,
    step = 1,
  ) => (
    <RenderNumber label={label} zh={zh} value={params[k]} initial={defaults[k]}
      min={min} max={max} step={step} change={value => set(old => ({ ...old, [k]: value }))} />
  );
  const finish = hit && api.graph ? readFinish(api.graph, hit, zh) : undefined;
  const ruler = useSurfaceRuler(hit, finish, paint, zh);
  useEffect(() => {
    if (panel !== "material") ruler.cancel();
    else if (ruler.active) walking(false);
  }, [panel, ruler.active]);
  function paint(value: Parameters<Props["api"]["paint"]>[0]) {
    if (!hit) return;
    const graph = api.graph;
    if (scope === "shared" && graph) {
      const obj = graph.objects.find((o) => o.entityId === hit.bodyId);
      const material =
        graph.materials.find((m) => m.face_bindings?.some(([id, f]) => id === obj?.id && f === hit.face)) ??
        graph.materials.find(
          (m) =>
            m.id ===
            (obj?.material_source === "object"
              ? obj.material
              : graph.layers.find((l) => l.id === obj?.layer)?.material),
        );
      if (material) {
        const targets: { bodyId: string; face?: string }[] = [];
        for (const o of graph.objects) {
          if (!o.entityId || o.owner.kind !== "model") continue;
          if (o.material_source === "object" && o.material === material.id) targets.push({ bodyId: o.entityId });
          for (const [id, face] of material.face_bindings ?? [])
            if (id === o.id) targets.push({ bodyId: o.entityId, face });
        }
        return api.paint(
          value,
          targets,
          false,
          undefined,
          graph.layers.filter((l) => l.material === material.id).map((l) => l.id),
        );
      }
    }
    return api.paint(value, [scope === "object" ? { bodyId: hit.bodyId } : hit]);
  }
  return (
    <div className="tr-host" aria-busy={!firstFrame && !error} onKeyDown={(e) => e.stopPropagation()}>
      <div className="tr-tools">
        <strong>TOMO Render</strong>
        <button onClick={() => layout(split ? "viewport" : "split", true)}>
          {split ? t("单窗", "Solo") : t("分屏", "Split")}
        </button>
        {split && (
          <button
            aria-pressed={sync}
            onClick={() => {
              walking(false);
              link(!sync);
            }}
          >
            {t("同步", "Sync")}
          </button>
        )}
        <button
          onClick={() => {
            walking(false);
            link(false);
            studio?.fit();
          }}
        >
          {t("全景缩放", "Fit")}
        </button>
        <Presentation studio={studio} width={width} zh={zh} report={api.report}
          settings={{ format, sky, atmosphere, metresPerUnit: metres, spp, denoise, transparent: trace && transparent }} />
        <button aria-pressed={panel === "camera"} onClick={() => show(panel === "camera" ? null : "camera")}>
          {t("相机", "Camera")}
        </button>
        <button aria-pressed={panel === "light"} onClick={() => show(panel === "light" ? null : "light")}>
          {t("光照", "Light")}
        </button>
        <select aria-label={t("PNG 宽度", "PNG width")} value={width} onChange={(e) => size(+e.target.value)}>
          {[1280, 1920, 2560, 3840].map((w) => (
            <option key={w}>{w}</option>
          ))}
        </select>
        <button disabled={!studio || !firstFrame || !materialsReady || !!error || compare} onClick={download}>
          {percent === null
            ? trace
              ? region ? t("局部重渲", "Render region") : t("光追 PNG", "Trace PNG")
              : "↓ PNG"
            : t("取消 ", "Cancel ") + percent + "%"}
        </button>
        <button disabled={!history.length || percent !== null} aria-pressed={compare}
          onClick={() => { walking(false); show(null); comparing(!compare); }}>
          {t("历史", "History")} · {history.length}/6
        </button>
        <button aria-label={t("关闭 TOMO Render", "Close TOMO Render")} onClick={() => layout("viewport", false)}>
          ×
        </button>
      </div>
      <div className="tr-view">
        <canvas
          ref={canvas}
          data-placing={ruler.active || fixtures.picking}
          onPointerDown={(e) => {
            down.current = [e.clientX, e.clientY];
            if (walk) e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e) => {
            if (ruler.active) ruler.move(e.nativeEvent.offsetX, e.nativeEvent.offsetY);
            if (walk && e.buttons === 1) studio?.look(e.movementX, e.movementY);
          }}
          onClick={(e) => {
            if (Math.hypot(e.clientX - down.current[0], e.clientY - down.current[1]) > 4) return;
            if (fixtures.picking) {
              fixtures.place(studio?.lightMount(e.clientX, e.clientY));
              return;
            }
            if (left) { show("camera"); return; }
            const next = studio?.pick(e.clientX, e.clientY);
            if (ruler.active) {
              ruler.pick(next && "bodyId" in next ? next : undefined, e.nativeEvent.offsetX, e.nativeEvent.offsetY);
              return;
            }
            const picked = next && "asset" in next ? next : undefined;
            const item = picked && assetContext?.w.instances.find(i=>i.key===picked.asset);
            selectAsset(picked && item ? {...picked,id:item.id}:undefined);
            select(next&&"bodyId" in next?next:undefined);
            applyTo("shared");
            show(next ? "material" : null);
          }}
        />
        {studio && firstFrame && materialsReady && right && <OptionSplit owner={studio} option={right} source={{view,meshes,hidden}}
          assets={assetContext} report={api.report}/>}
        {compare && history.length > 0 && <Comparison frames={history} zh={zh} report={api.report}
          close={() => comparing(false)} />}
        {(format || drawing || region) && <SafeFrame format={format}>
          <RegionBox value={region} select={drawing} change={r => { selectRegion(r); drawRegion(false); }}/>
        </SafeFrame>}
        {(region || drawing) && <button style={{position:"absolute",left:10,bottom:10}}
          onClick={() => {selectRegion(undefined); drawRegion(false);}}>{t("清除框选","Clear region")}</button>}
        <div className="tr-progress" hidden={percent===null}>
          <header><span>{t("路径追踪","Path tracing")} · {percent}%</span>
          <button onClick={()=>job.current?.abort()}>{t("取消出图","Cancel render")}</button></header>
          <canvas ref={preview} aria-label={t("渐进预览","Progressive preview")}/>
          <progress value={percent??0} max={100}/>
        </div>
        {error ? <output role="alert">{error}</output> : !firstFrame ? <output role="status">{studio ? t("正在准备场景和材质…", "Preparing scene and materials…") : t("正在启动渲染器…", "Starting renderer…")}</output> : null}
        {ruler.overlay}
        {fixtures.overlay}
        <aside style={{ display: panel && !ruler.active ? undefined : "none" }}>
            <button className="tr-close" aria-label={t("关闭面板", "Close panel")} onClick={() => show(null)}>
              ×
            </button>
            {panel === "light" && (
              <>
                {fixtures.panel}
                <b>{t("日照与环境", "Sun & environment")}</b>
                {slider("EV", "ev", -3, 3, 0.1)}
                <button disabled={!studio} onClick={() => meter(studio!).then(ev => set(old => ({...old, ev}))).catch(e => api.report(String(e)))}>
                  {t("自动曝光 · 测光并锁定","Auto exposure · meter & lock")}
                </button>
                <RenderNumber label={t("高光压缩 %","Highlights %")} zh={zh} min={0} max={100} initial={0} step={1}
                  value={atmosphere.highlights ?? 0} change={highlights => grade(old => ({...old, highlights}))}/>
                <RenderNumber label={t("饰面微倒角 mm","Edge bevel mm")} zh={zh} min={0} max={10} initial={0} step={0.5}
                  value={atmosphere.edgeBevelMm ?? 0} change={edgeBevelMm => grade(old => ({...old, edgeBevelMm}))}/>
                {linked ? <p role="status">{t("正在同步建模视口太阳与阴影；关闭同步后可单独设置。","Sun and shadows follow the modeling viewport. Disable Sync for independent settings.")} ({effectiveSun.altitude.toFixed(1)}°, {effectiveSun.azimuth.toFixed(1)}°)</p> : capturedSun?<><p>{t("已恢复保存视图的太阳位置。","Saved view sun restored.")} ({effectiveSun.altitude.toFixed(1)}°, {effectiveSun.azimuth.toFixed(1)}°)</p><button onClick={()=>setCapturedSun(undefined)}>{t("返回独立太阳设置","Return to independent sun settings")}</button></>:<SolarPanel zh={zh} value={solar} change={setSolar} />}
                {!savedSky&&<EmbeddedWeatherControls zh={zh}/>}
                {!linked&&!capturedSun&&!solar && <>
                  {slider(t("高度角 °", "Altitude °"), "altitude", 3, 87)}
                  {slider(t("方位角 °", "Azimuth °"), "azimuth", -180, 180)}
                </>}
                {!linked&&!capturedSun&&<label><input type="checkbox" checked={params.shadowsEnabled} onChange={e=>set(old=>({...old,shadowsEnabled:e.target.checked}))}/>{t("太阳阴影","Solar shadows")}</label>}
                {savedSky?<p>{t("当前设计方案使用已保存的天空；开启同步可使用实时天空。","This design uses its saved sky. Enable Sync for the live sky.")}</p>:<RenderSky zh={zh} sky={sky} visible={visible} />}
                <AtmospherePanel zh={zh} value={atmosphere} edit={grade}
                  apply={({sky, atmosphere, ...sun}) => {
                    set(old => linked||capturedSun?({...old,ev:sun.ev}):({...old,...sun}));
                    grade(atmosphere);
                    setHdri({sky, visible});
                  }}
                />
              </>
            )}
            {panel === "camera" && (
              <>
                <b>{t("相机与机位", "Camera & views")}</b>
                <label>
                  <input type="checkbox" checked={trace} onChange={(e) => setTrace(e.target.checked)} />
                  {t("静帧路径追踪 · CPU", "Path-traced still · CPU")}
                </label>
                {trace && <button disabled={!history.some(h => h.trace) || percent !== null}
                  onClick={() => { show(null); walking(false); drawRegion(true); }}>
                  {t("框选重渲 · 先出整图","Region · render a full still first")}
                </button>}
                <Output transparent={transparent} setTransparent={setTransparent} zh={zh} format={format} change={frame} trace={trace} spp={spp} samples={samples} denoise={denoise} filter={filter}/>
                {split && sync ? (
                  <p>{t("同步中，关闭同步可调焦距", "Unlink to change lens")}</p>
                ) : (
                  <>
                    {slider(t("焦距 mm", "Lens mm"), "mm", 14, 150)}
                    <label>
                      {t("水平视角 °", "Horizontal FOV °")} {Math.round((360 / Math.PI) * Math.atan(17.5 / params.mm))}
                      <input
                        type="range"
                        min="14"
                        max="102"
                        value={(360 / Math.PI) * Math.atan(17.5 / params.mm)}
                        onChange={(e) => {
                          link(false);
                          set({ ...params, mm: Math.round(17.5 / Math.tan((+e.target.value * Math.PI) / 360)) });
                        }}
                      />
                    </label>
                  </>
                )}
                <label>
                  <input
                    type="checkbox"
                    checked={params.vertical}
                    onChange={(e) => set({ ...params, vertical: e.target.checked })}
                  />
                  {t("两点透视", "Two-point perspective")}
                </label>
                {slider(t("光圈直径 mm", "Aperture mm"), "aperture", 0, 80)}
                {slider(t("对焦距离 m", "Focus m"), "focus", 0.5, 100, 0.5)}
                <label>
                  {t("人眼高度 m", "Eye height m")} {height}
                  <input
                    type="range"
                    min=".5"
                    max="3"
                    step=".05"
                    value={height}
                    onChange={(e) => eye(+e.target.value)}
                  />
                </label>
                <button
                  aria-pressed={walk}
                  onClick={() => {
                    link(false);
                    walking(!walk);
                  }}
                >
                  {t("步行", "Walk")} WASD
                </button>
                <button disabled={!studio} onClick={() => scenes.save(undefined, true)}>
                  ＋ {t("保存机位", "Save view")}
                </button>
              </>
            )}
            {studio && firstFrame && materialsReady && panel==="camera" && <OptionControls zh={zh} studio={studio} source={{view,meshes,hidden}}
              assets={assetContext} options={scenes.options} lights={lights} atmosphere={atmosphere} savedSky={savedSky?.sky}/>}
            {studio && firstFrame && materialsReady && <div style={{ display: panel === "camera" ? "contents" : "none" }}><Batch designs={options.items} active={left} body={hit?.bodyId} solar={linked||capturedSun?undefined:solar} transparent={transparent} atmosphere={atmosphere} lights={lights} spp={spp} denoise={denoise} views={views} zh={zh} studio={studio} trace={trace} width={width} assets={assetContext} source={{view,meshes,hidden,sceneVisibility}} report={api.report} /></div>}
            {panel === "camera" && (
              <>
                {views.map((v, i) => (
                  <div key={v.id} className="tr-saved">
                    <button onClick={() => scenes.visit(v, false, true)}>
                      {v.name}
                      {v.render && " · " + Math.round(v.render.mm) + " mm"}
                    </button>
                    <button onClick={() => scenes.remove(v.id)}>×</button>
                  </div>
                ))}
              </>
            )}
            {panel==="material" && asset && assetContext && <>
              <b>{assetContext.w.items.get(asset.id)?.name}</b>
              <FinishEditor key={asset.asset+":"+asset.zone} w={assetContext.w} instance={asset.asset} initial={asset.zone} zh={zh}/>
            </>}
            {panel === "material" && hit && (
              <>
                <b>{finish?.name ?? t("表面材质", "Surface")}</b>
                <label>
                  <select value={scope} onChange={(e) => applyTo(e.target.value)}>
                    <option value="shared">{t("编辑共用材质", "Edit shared finish")}</option>
                    <option value="face">{t("仅此面", "This face")}</option>
                    <option value="object">{t("整件，保留面覆盖", "Object, retain overrides")}</option>
                  </select>
                </label>
                {ruler.button}
                <form
                  key={[hit.bodyId, hit.face, finish?.color, finish?.textureId, finish?.appearance?.metalness, finish?.appearance?.roughness, finish?.appearance?.opacity, finish?.emission?.color, finish?.emission?.strength].join("/")}
                  onSubmit={(e) => {
                    e.preventDefault();
                    const data = new FormData(e.currentTarget);
                    paint({
                      name: finish?.name ?? "RGB",
                      textureId: finish?.textureId,
                      materialId: "default",
                      color: String(data.get("color")),
                      emission: { color: String(data.get("emissiveColor")), strength: Number(data.get("emissiveStrength")) },
                      appearance: {
                        metalness: Number(data.get("metalness")),
                        opacity: Number(data.get("opacity")),
                        roughness: Number(data.get("roughness")),
                      },
                    });
                  }}
                >
                  <input type="color" name="color" aria-label="Color" defaultValue={finish?.color ?? "#bbbbbb"} />
                  <label className="tr-emission">
                    {t("发光颜色", "Emission color")}
                    <input name="emissiveColor" type="color" defaultValue={finish?.emission?.color ?? "#fff4dc"} />
                  </label>
                  <label className="tr-emission">
                    {t("发光强度", "Emission strength")}
                    <input name="emissiveStrength" type="number" min={0} step="any"
                      defaultValue={finish?.emission?.strength ?? 0} />
                  </label>
                  <button type="submit">{t("应用", "Apply")}</button>
                  {(["metalness", "roughness", "opacity"] as const).map((k, i) => (
                    <label key={k}>
                      {t(["金属度", "粗糙度", "不透明度"][i], k)}
                      <input
                        name={k}
                        type="range"
                        min="0"
                        max="1"
                        step=".01"
                        defaultValue={finish?.appearance?.[k] ?? [0, 0.6, 1][i]}
                      />
                    </label>
                  ))}
                </form>
                <MaterialLibrary zh={zh} project={api.tray.project} active={finish} choose={paint} />
              </>
            )}
          </aside>
      </div>
    </div>
  );
}
