import { edgeLayer, inkedPng, type Stroke } from "./edgeOverlay";
import { finishBytes, tileStride } from "../materials/placement";
import { liveDetailGains, liveDetailMaps } from "../materials/liveDetail";
import { bevelTiles } from "../materials/bevel";
import { bevelWidths, watchFinishDetail } from "../materials/detailSettings";
import { coefficients, neutral, type Atmosphere } from "./atmosphere";
import * as T from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { fitShadow, shadowResolution } from "./shadow";
import type { PaneState } from "../viewport/cameraController";
import { cropped } from "./frame";
import { Surfaces, type Source } from "./scene";

interface GPU {
  set_fixtures(rows: Float32Array): void;
  finish_maps(pixels: Uint8Array): void;
  finish_gains(gains: Uint8Array): void;
  grade(values: Float32Array): void;
  upload(vertices: Float32Array, solid: number, tiles: Float32Array, emission: Float32Array, maps: Uint8Array, finishes: Uint8Array, placements: Float32Array): void;
  patch_upload?(vertices: Float32Array, solid: number, tiles: Float32Array, emission: Float32Array, placements: Float32Array, dirty: Uint32Array): void;
  environment(w: number, h: number, data: Uint8Array, atlas: Uint8Array, assetBase: number): void;
  set_shadow_resolution?(requested: number): number;
  set_shadows_enabled?(enabled:boolean):void;
  sky_environment?(w:number,h:number,data:Uint8Array):void;
  draw(w: number, h: number, params: Float32Array, moving: boolean, style: number, metres: number): void;
  free(): void;
}
interface Module {
  default(): Promise<unknown>;
  open(canvas: HTMLCanvasElement, webgpu: boolean): Promise<GPU>;
}
let loading: Promise<Module> | undefined;
export function prepareRenderer() {
  const url = new URL(import.meta.env.BASE_URL + "tomo-render/tomo_render.js", document.baseURI).href;
  return (loading ??= import(/* @vite-ignore */ url).then(async (m: Module) => {
    await m.default();
    return m;
  }).catch(error => { loading = undefined; throw error; }));
}
export async function start(canvas: HTMLCanvasElement, deferMaterials = false) {
  const moduleReady = prepareRenderer();
  const maps = deferMaterials ? undefined : liveDetailMaps();
  // A texture failure must be observed even while device creation is pending.
  void maps?.catch(() => {});
  // Use the GL path for software-only adapters so modeling and rendering
  // share the browser compositor instead of starting a software Vulkan device.
  const web = navigator as {
    gpu?: {
      requestAdapter(options: { powerPreference: string }): Promise<{
        info?: { isFallbackAdapter?: boolean };
        isFallbackAdapter?: boolean;
      } | null>;
    };
  };
  const [mod, adapter] = await Promise.all([
    moduleReady, web.gpu?.requestAdapter({ powerPreference: "high-performance" }),
  ]);
  const gpu = await mod.open(canvas, !!adapter && !(adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter));
  try {
    if (maps) gpu.finish_maps(await maps);
    return gpu;
  } catch (error) {
    gpu.free();
    throw error;
  }
}
export type CameraSource = (preset?: PaneState["preset"]) => PaneState | undefined;
export type Shot = {
  eye: [number, number, number];
  target: [number, number, number];
  mm: number;
  vertical: boolean;
  ev: number;
  altitude: number;
  azimuth: number;
  shadowsEnabled?:boolean;
  aperture: number;
  focus: number;
};
const z = new T.Vector3(0, 0, 1);
const toGPU = new T.Matrix4().set(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0.5, 0.5, 0, 0, 0, 1);
const project = (c: T.Camera) => toGPU.clone().multiply(c.projectionMatrix).multiply(c.matrixWorldInverse);
export function lens(camera: T.PerspectiveCamera, eye: T.Vector3, target: T.Vector3, vertical: boolean) {
  if (!camera || !eye || !target) return;
  const forward = target.clone().sub(eye);
  const horizontal = Math.hypot(forward.x, forward.y);
  camera.position.copy(eye);
  camera.up.copy(z);
  camera.updateProjectionMatrix();
  if (vertical && Number.isFinite(horizontal) && horizontal > 1e-5) {
    camera.lookAt(target.x, target.y, eye.z);
    const denom = horizontal;
    camera.projectionMatrix.elements[9] = (camera.projectionMatrix.elements[5] * forward.z) / denom;
    try { camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert(); } catch { /* ignore */ }
  } else camera.lookAt(target);
  camera.updateMatrixWorld();
}
// Offset the entrance pupil while preserving projection at the focal plane.
export function sampleCamera(
  camera: T.PerspectiveCamera | T.OrthographicCamera,
  i: number,
  count: number,
  w: number,
  h: number,
  aperture: number,
  focus: number,
) {
  if (!camera) return new T.PerspectiveCamera();
  const c = camera.clone();
  const m = c.projectionMatrix.elements;
  const idx = Number.isFinite(i) ? i : 0;
  const n = Number.isFinite(count) && count > 0 ? count : 1;
  if (c instanceof T.PerspectiveCamera && Number.isFinite(aperture) && aperture > 0 && Number.isFinite(focus) && focus !== 0) {
    const r = aperture * 0.0005 * Math.sqrt((idx + 0.5) / n),
      angle = idx * 2.39996323;
    const dx = r * Math.cos(angle),
      dy = r * Math.sin(angle);
    c.translateX(dx);
    c.translateY(dy);
    m[8] -= (dx * m[0]) / focus;
    m[9] -= (dy * m[5]) / focus;
    c.updateMatrixWorld();
  }
  const offset = c instanceof T.PerspectiveCamera ? 8 : 12;
  const sw = Number.isFinite(w) && w !== 0 ? w : 1;
  const sh = Number.isFinite(h) && h !== 0 ? h : 1;
  m[offset] += (((idx + 0.5) / n - 0.5) * 2) / sw;
  m[offset + 1] += (((((idx * (n === 4 ? 3 : 5)) % n) + 0.5) / n - 0.5) * 2) / sh;
  return c;
}
// Interpolate magnification in stops so a telephoto cut doesn't jump at the wide end.
export function travelLens(from: Pick<Shot, "mm" | "ev">, to: Pick<Shot, "mm" | "ev">, t: number) {
  if (!from || !to) return { mm: 0, ev: 0 };
  const tt = Number.isFinite(t) ? Math.min(1, Math.max(0, t)) : 0;
  const fromMm = Number.isFinite(from.mm) ? from.mm : 0;
  const toMm = Number.isFinite(to.mm) ? to.mm : 0;
  let mm = 0;
  if (fromMm > 0 && toMm >= 0) {
    const ratio = toMm / fromMm;
    if (Number.isFinite(ratio) && ratio >= 0) mm = fromMm * ratio ** tt;
    else mm = fromMm;
  } else {
    mm = fromMm + (toMm - fromMm) * tt;
  }
  const ev = T.MathUtils.lerp(Number.isFinite(from.ev) ? from.ev : 0, Number.isFinite(to.ev) ? to.ev : 0, tt);
  return { mm, ev };
}
export class Studio {
  scene = new Surfaces();
  camera = new T.PerspectiveCamera();
  output = new T.PerspectiveCamera();
  ortho = new T.OrthographicCamera();
  controls: OrbitControls;
  radius = 1;
  center = new T.Vector3();
  dirty = true;
  sync = false;
  follow?: Studio;
  visible = true;
  vertical = false;
  frameRatio = 0;
  ev = -0.5;
  altitude = 37;
  azimuth = -45;
  private solarShadows=true;
  get shadowsEnabled(){return this.solarShadows;}
  set shadowsEnabled(enabled:boolean|undefined){
    const next=enabled??true;
    if(next===this.solarShadows)return;
    if(!this.gpu.set_shadows_enabled){if(!next)this.error("Renderer does not support disabling solar shadows; reload the updated renderer.");return;}
    this.gpu.set_shadows_enabled(next);this.solarShadows=next;this.dirty=true;
  }
  mm = 35;
  lastMotion = 0;
  raf = 0;
  sample = 0;
  aperture = 0;
  focus = 10;
  style = 0;
  stroke?: Stroke;
  previewEdges = true;
  private metres = 1;
  private edgeBevelMm = 0;
  private widths = bevelWidths();
  private rawTiles: Float32Array = new Float32Array();
  private refreshEdges() {
    if (!this.solid) return;
    this.tiles = bevelTiles(this.vertices, this.rawTiles, this.solid, this.edgeBevelMm, this.metres, this.widths);
    if (this.waitingForTextures) return;
    this.gpu.upload(this.vertices, this.solid, this.tiles, this.emission, this.masked ? this.assetMaps : new Uint8Array(),
      this.masked ? this.atlas : new Uint8Array(), this.placements);
    this.dirty = true;
  }
  private ink?: HTMLCanvasElement;
  private inkJob?: AbortController;
  private clearInk() {
    this.inkJob?.abort();
    this.ink?.remove();
    this.ink = undefined;
  }
  private async previewInk(width: number) {
    const job = new AbortController();
    this.inkJob = job;
    try {
      const ink = await edgeLayer(this.frameInput(width, 0), job.signal);
      if (!ink || job.signal.aborted) return;
      this.ink = ink;
      ink.className = "tr-edge-overlay";
      this.canvas.after(ink);
    } catch (e) {
      if (!job.signal.aborted) this.error(String(e));
    }
  }
  walking = false;
  keys = new Set<string>();
  tick = 0;
  motionScale = 0.75;
  private nextScaleChange = 0;
  private wasMoving = false;
  look(dx: number, dy: number) {
    const eye = this.camera.position;
    const v = this.controls.target.clone().sub(eye);
    const angle = Math.atan2(v.y, v.x) - dx * 0.004;
    const pitch = T.MathUtils.clamp(Math.atan2(v.z, Math.hypot(v.x, v.y)) - dy * 0.004, -1.53, 1.53);
    this.controls.target.set(Math.cos(angle), Math.sin(angle), Math.tan(pitch)).setLength(v.length()).add(eye);
    this.camera.lookAt(this.controls.target);
  }
  walk(eye: number) {
    this.walking = true;
    this.transition = undefined;
    this.camera.position.z = eye;
    this.controls.target.z = eye;
    this.controls.update();
  }
  step(now: number) {
    const speed = Math.min(0.08, (now - this.tick) / 1000) * 1.65;
    this.tick = now;
    if (!this.walking || this.sync || !this.keys.size) return;
    const forward = this.controls.target.clone().sub(this.camera.position).setZ(0).normalize();
    const right = forward.clone().cross(z);
    const axis = (a: string, b: string) => Number(this.keys.has(a)) - Number(this.keys.has(b));
    const delta = forward.multiplyScalar(axis("w", "s")).addScaledVector(right, axis("d", "a")).setLength(speed);
    this.camera.position.add(delta);
    this.controls.target.add(delta);
    this.controls.update();
  }
  transition?: { from: Shot; to: Shot; start: number; duration: number; lens: Pick<Shot, "mm" | "ev"> };
  current: T.Camera = this.output;
  previous = new T.Matrix4();
  private grading = coefficients(neutral, 1);
  private fixtures: Float32Array = new Float32Array();
  setFixtures(data: Float32Array) {
    this.fixtures = data;
    this.gpu.set_fixtures(data);
    this.dirty = true;
  }
  setAtmosphere(value: Atmosphere, metres: number) {
    const width = value.edgeBevelMm ?? 0;
    const rebuild = width !== this.edgeBevelMm || metres !== this.metres;
    this.metres = metres;
    this.edgeBevelMm = width;
    if (rebuild) this.refreshEdges();
    this.grading = coefficients(this.altitude <= 0 ? { ...value, sun: 0 } : value, metres);
    this.gpu.grade(this.grading);
    this.dirty = true;
  }
  private gainCount = liveDetailGains().length;
  private readonly stopDetail: () => void;
  constructor(
    readonly canvas: HTMLCanvasElement,
    readonly gpu: GPU,
    readonly source: CameraSource,
    readonly error: (s: string) => void,
    public atlas: Uint8Array,
    private materialsPending = false,
    private onFirstFrame?: () => void,
  ) {
    if (materialsPending) this.gainCount = 0;
    this.renderAtlas = atlas;
    this.gpu.grade(this.grading);
    const syncDetail = () => {
      const next = bevelWidths();
      if (next.some((v,i) => this.widths[i] !== v)) {
        this.widths = next;
        this.refreshEdges();
      }
      const gains = liveDetailGains();
      if (!this.materialsPending && gains.length === this.gainCount) this.gpu.finish_gains(gains);
      this.dirty = true;
    };
    syncDetail();
    this.stopDetail = watchFinishDetail(syncDetail);
    this.camera.up.copy(z);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.addEventListener("start", () => (this.transition = undefined));
    this.fit();
    this.raf = requestAnimationFrame(this.frame);
  }
  private emission = new Float32Array();
  private tiles: Float32Array = new Float32Array();
  private solid = 0;
  private masked = false;
  private assetMaps: Uint8Array = new Uint8Array();
  private renderAtlas: Uint8Array;
  private placements = new Float32Array();
  private vertices: Float32Array = new Float32Array();
  private sceneReady = false;
  private needsTextures = false;
  private get waitingForTextures() { return this.materialsPending && this.needsTextures; }
  private environment = { stride: 1, sky: new Uint8Array([78, 87, 98, 255]) };
  update(source: Source) {
    const empty = this.scene.bounds.isEmpty();
    const { data, placements, solid, tiles, emission, assetMaps, masked, patch } = this.scene.build(source,undefined,true);
    const previousPlacements = this.placements;
    this.placements = placements;
    this.vertices = data;
    this.rawTiles = tiles;
    this.tiles = bevelTiles(data, tiles, solid, this.edgeBevelMm, this.metres, this.widths);
    this.emission = emission;
    this.masked = masked;
    this.solid = solid;
    this.sceneReady = true;
    // A plain scene can draw immediately. Never sample an unloaded texture
    // (including cutouts) or display an invented material on a textured scene.
    this.needsTextures = patch===undefined && tiles.some((value, i) => i % tileStride === 0 && value !== 0);
    if (!this.waitingForTextures) {
      if (patch && !masked && !this.needsTextures && this.tiles===tiles && this.gpu.patch_upload) {
        if (patch.length || placements.length!==previousPlacements.length || placements.some((v,i)=>v!==previousPlacements[i])) this.gpu.patch_upload(data, solid, tiles, emission, placements, patch);
      }
      else this.gpu.upload(data, solid, this.tiles, emission, masked ? assetMaps : new Uint8Array(), masked ? this.atlas : new Uint8Array(), placements);
    }
    if (this.assetMaps !== assetMaps) {
      this.assetMaps = assetMaps;
      if (!this.waitingForTextures) this.rebuildAtlas();
    }
    if (data.length) {
      this.radius = this.scene.bounds.getBoundingSphere(new T.Sphere()).radius || 1;
      this.scene.bounds.getCenter(this.center);
      if (empty) this.fit();
    }
    this.dirty = true;
  }
  async setAtlas(atlas: Uint8Array) {
    if (atlas === this.atlas && !this.materialsPending) return true;
    const pending = liveDetailMaps();
    const details = await pending;
    if (pending !== liveDetailMaps() || this.disposed) return false;
    this.gpu.finish_maps(details);
    const gains = liveDetailGains();
    this.gainCount = gains.length;
    this.gpu.finish_gains(gains);
    this.atlas = atlas;
    const deferred = this.waitingForTextures;
    this.materialsPending = false;
    if (this.masked || deferred) this.gpu.upload(this.vertices, this.solid, this.tiles, this.emission, this.masked ? this.assetMaps : new Uint8Array(), this.masked ? atlas : new Uint8Array(), this.placements);
    this.rebuildAtlas();
    return true;
  }
  private rebuildAtlas() {
    if (this.assetMaps.length) {
      const merged = new Uint8Array(this.atlas.length + this.assetMaps.length);
      merged.set(this.atlas);
      merged.set(this.assetMaps, this.atlas.length);
      this.renderAtlas = merged;
    } else {
      this.renderAtlas = this.atlas;
    }
    this.uploadEnvironment();
  }
  private environmentUploaded=false;
  private uploadEnvironment() {
    const { stride, sky } = this.environment;
    this.gpu.environment(stride, sky.length / (4 * stride), sky, this.renderAtlas, this.atlas.length / finishBytes);
    this.environmentUploaded=true;
    this.dirty = true;
  }
  private lastSkyMap?:T.DataTexture;
  private hasSkyMap=false;
  sky(map?: T.DataTexture) {
    if(this.hasSkyMap&&map===this.lastSkyMap)return;
    this.lastSkyMap=map;this.hasSkyMap=true;
    if (map) {
      const { width, height, data } = map.image;
      const bytes = new Uint8Array(data.length);
      for (let i = 0; i < data.length; i++)
        bytes[i] = Math.min(255, Math.sqrt(T.DataUtils.fromHalfFloat(data[i]) / 8) * 255);
      this.environment = { stride: width, sky: bytes };
    } else {
      this.environment = { stride: 1, sky: new Uint8Array([78, 87, 98, 255]) };
    }
    if (!this.waitingForTextures) {
      const {stride,sky}=this.environment;
      if(this.environmentUploaded&&this.gpu.sky_environment){this.gpu.sky_environment(stride,sky.length/(4*stride),sky);this.dirty=true;}
      else this.uploadEnvironment();
    }
  }
  fit() {
    this.transition = undefined;
    this.controls.target.copy(this.center);
    const cw = Number.isFinite(this.canvas?.clientWidth) ? this.canvas.clientWidth : 0;
    const ch = Number.isFinite(this.canvas?.clientHeight) ? this.canvas.clientHeight : 0;
    const aspect = (ch !== 0 ? cw / Math.max(ch, 1) : 1) || 1;
    const safeAspect = Number.isFinite(aspect) && aspect > 0 ? aspect : 1;
    const safeRadius = Number.isFinite(this.radius) && this.radius > 0 ? this.radius : 1;
    const safeMm = Number.isFinite(this.mm) && this.mm > 0 ? this.mm : 35;
    const denom = 35 / Math.max(1, safeAspect);
    const ratio = denom !== 0 ? (2 * safeMm) / denom : 0;
    const distance = safeRadius * 1.1 * Math.hypot(1, ratio);
    this.camera.position.set(0.65, -1, 0.42).setLength(Number.isFinite(distance) && distance > 0 ? distance : safeRadius).add(this.center);
    this.controls.update();
    this.dirty = true;
  }
  shot(): Shot {
    const denom = Math.tan(T.MathUtils.degToRad(this.output.fov / 2)) * this.output.aspect;
    const syncMm = Number.isFinite(denom) && denom !== 0 ? 17.5 / denom : this.mm;
    return {
      eye: this.camera.position.toArray(),
      target: this.controls.target.toArray(),
      mm: this.sync ? syncMm : (this.transition?.lens?.mm ?? this.mm),
      vertical: this.vertical,
      ev: this.transition?.lens?.ev ?? this.ev,
      altitude: this.altitude,
      azimuth: this.azimuth,
      shadowsEnabled:this.shadowsEnabled,
      aperture: this.aperture,
      focus: this.focus,
    };
  }
  recall(to: Shot, duration = 1500) {
    const from = this.shot();
    const d = Number.isFinite(duration) && duration >= 0 ? duration : 1500;
    this.transition = { from, to, duration: d, start: performance.now(), lens: from };
  }
  animate(now: number) {
    if (!this.transition) return;
    const { from, to, start } = this.transition;
    const duration = Number.isFinite(this.transition.duration) && this.transition.duration >= 0 ? this.transition.duration : 0;
    const t = duration ? T.MathUtils.smoothstep(now, start, start + duration) : 1;
    this.transition.lens = travelLens(from, to, t);
    this.dirty = true;
    const a = new T.Vector3().fromArray(Array.isArray(from.eye) ? from.eye : [0, 0, 0]).sub(new T.Vector3().fromArray(Array.isArray(from.target) ? from.target : [0, 0, 0]));
    const b = new T.Vector3().fromArray(Array.isArray(to.eye) ? to.eye : [0, 0, 0]).sub(new T.Vector3().fromArray(Array.isArray(to.target) ? to.target : [0, 0, 0]));
    const aLen = a.length();
    const bLen = b.length();
    const safeALen = aLen > 0 ? aLen : 1;
    const safeBLen = bLen > 0 ? bLen : 1;
    const distance = T.MathUtils.lerp(aLen, bLen, t);
    const an = a.clone().divideScalar(safeALen);
    const bn = b.clone().divideScalar(safeBLen);
    const rotation = new T.Quaternion().setFromUnitVectors(an, bn);
    this.controls.target.fromArray(Array.isArray(from.target) ? from.target : [0, 0, 0]).lerp(new T.Vector3().fromArray(Array.isArray(to.target) ? to.target : [0, 0, 0]), t);
    this.camera.position
      .copy(a)
      .applyQuaternion(new T.Quaternion().slerp(rotation, t))
      .multiplyScalar(distance)
      .add(this.controls.target);
    this.controls.update();
    if (t === 1) this.transition = undefined;
  }
  frame = (now: number) => {
    try {
      this.step(now);
      this.animate(now);
      this.draw(now);
      this.raf = requestAnimationFrame(this.frame);
    } catch (e) {
      this.error(String(e));
    }
  };
  draw(now: number, exportWidth?: number, ratio=0) {
    if (this.waitingForTextures || (this.onFirstFrame && !this.sceneReady)) return;
    const c = this.canvas;
    const cw = Number.isFinite(c?.clientWidth) ? c.clientWidth : 0;
    const ch = Number.isFinite(c?.clientHeight) ? c.clientHeight : 0;
    const aspect = ch !== 0 ? cw / ch : 1;
    if (!cw || !ch) return;
    const linked = this.sync ? this.source() : undefined;
    this.controls.enabled = !linked && !this.walking;
    if (linked) {
      this.camera.position.copy(linked.camera.position);
      this.controls.target.copy(linked.target);
    }
    const src = linked?.camera;
    const lensSettings = this.transition?.lens ?? this;
    if (src instanceof T.OrthographicCamera) {
      const o = this.ortho.copy(src);
      o.right = ((o.top - o.bottom) * aspect) / 2;
      o.left = -o.right;
      o.updateProjectionMatrix();
      o.updateMatrixWorld();
      this.current = o;
    } else {
      const cam = this.output;
      cam.aspect = aspect;
      const safeRadius = Number.isFinite(this.radius) && this.radius > 0 ? this.radius : 1;
      cam.near = safeRadius * 0.0005;
      cam.far = this.camera.position.distanceTo(this.center) + safeRadius * 4;
      if (src instanceof T.PerspectiveCamera) cam.fov = src.getEffectiveFOV();
      else {
        const denom = (Number.isFinite(lensSettings?.mm) ? lensSettings.mm : this.mm) * aspect;
        cam.fov = Number.isFinite(denom) && denom !== 0 ? T.MathUtils.radToDeg(2 * Math.atan(17.5 / denom)) : cam.fov;
      }
      this.camera.fov = cam.fov;
      this.camera.aspect = aspect;
      this.camera.updateProjectionMatrix();
      lens(cam, this.camera.position, this.controls.target, this.vertical);
      this.current = cam;
    }
    if (this.follow) {
      const owner = this.follow;
      this.current = owner.current;
      this.camera.position.copy(owner.camera.position);
      this.controls.target.copy(owner.controls.target);
      this.aperture = owner.aperture;
      this.focus = owner.focus;
      if (this.style !== owner.style) { this.style = owner.style; this.dirty = true; }
    }
    const vp = project(this.current);
    if (this.transition || !this.previous.equals(vp)) {
      const dt = now - this.lastMotion;
      // Resizing recreates all frame attachments. Pick a tier for a short
      // interval rather than reallocating textures on every pointer event.
      if (dt > 0 && dt < 180 && now >= this.nextScaleChange) {
        this.motionScale = T.MathUtils.clamp(this.motionScale + (dt > 38 ? -0.25 : dt < 20 ? 0.25 : 0), 0.5, 1);
        this.nextScaleChange = now + 400;
      }
      this.lastMotion = now;
      this.previous.copy(vp);
      this.dirty = true;
    }
    const moving = now - this.lastMotion < 180;
    // Restart the still pass even if the motion tier already matches the display resolution.
    if (moving !== this.wasMoving) this.dirty = true;
    this.wasMoving = moving;
    const scale = moving ? this.motionScale : Math.min(2, devicePixelRatio);
    const safeRatio = Number.isFinite(ratio) && ratio > 0 ? ratio : 0;
    const denomRatio = safeRatio || (Number.isFinite(aspect) && aspect > 0 ? aspect : 1);
    const w = exportWidth ?? Math.min(3840, Math.max(1, Math.round(cw * scale)));
    const h = Math.max(1, Math.round(w / denomRatio));
    const samples = this.aperture ? 16 : 4;
    if (this.dirty || exportWidth || c.width !== w || c.height !== h) this.sample = 0;
    if (this.sample >= (moving ? 1 : samples)) return;
    if (c.width !== w) c.width = w;
    if (c.height !== h) c.height = h;
    if (this.sample === 0 && !exportWidth) {
      this.clearInk();
      if (this.previewEdges && this.stroke && !moving) void this.previewInk(w);
    }
    const r = this.radius;
    const sun = this.sunDirection();
    const light = new T.OrthographicCamera(-r, r, r, -r, r * 0.5, r * 3.5);
    light.position.copy(this.center).addScaledVector(sun, 2 * r);
    light.up.copy(z);
    light.lookAt(this.center);
    light.updateMatrixWorld();
    const count = exportWidth ? samples : moving ? 1 : samples;
    const end = exportWidth ? count : this.sample + 1;
    const projection = cropped(this.current,aspect,ratio);
    if(this.shadowsEnabled){
      const shadowSize = this.gpu.set_shadow_resolution?.(shadowResolution(w, h, moving && !exportWidth)) ?? 2048;
      fitShadow(light, projection, this.scene.shadowBounds, r, shadowSize);
    }
    for (; this.sample < end; this.sample++) {
      const cam = sampleCamera(
        projection as T.PerspectiveCamera | T.OrthographicCamera,
        this.sample,
        count,
        w,
        h,
        moving && !exportWidth ? 0 : this.aperture,
        this.focus,
      );
      const matrix = project(cam);
      this.gpu.draw(
        w,
        h,
        new Float32Array([
          ...matrix.elements,
          ...matrix.clone().invert().elements,
          ...project(light).elements,
          ...cam.position.toArray(),
          2 ** lensSettings.ev,
          ...sun.toArray(),
          Number(this.visible),
          w,
          h,
          1,
          1 / (this.sample + 1),
        ]),
        moving && !exportWidth,
        this.style, this.metres,
      );
    }
    this.dirty = !!exportWidth;
    if (this.onFirstFrame && this.sceneReady) {
      const notify = this.onFirstFrame;
      this.onFirstFrame = undefined;
      notify();
    }
  }
  private pointerRay(x: number, y: number) {
    const rect = this.canvas.getBoundingClientRect(),
      ray = new T.Raycaster();
    const rw = rect.width !== 0 ? rect.width : 1;
    const rh = rect.height !== 0 ? rect.height : 1;
    ray.setFromCamera(
      new T.Vector2((2 * (x - rect.left)) / rw - 1, 1 - (2 * (y - rect.top)) / rh),
      this.current,
    );
    return ray;
  }
  pick(x: number, y: number) {
    return this.scene.pick(this.pointerRay(x, y));
  }
  lightMount(x: number, y: number) {
    return this.scene.lightMount(this.pointerRay(x, y));
  }
  private sunDirection() {
    const sun = new T.Vector3();
    const azimuth = Number.isFinite(this.azimuth) ? this.azimuth : 0;
    const altitude = Number.isFinite(this.altitude) ? this.altitude : 0;
    const angle = T.MathUtils.degToRad(azimuth);
    const elevation = T.MathUtils.degToRad(altitude);
    const horizontal = Math.cos(elevation);
    sun.set(horizontal * Math.cos(angle), horizontal * Math.sin(angle), Math.sin(elevation));
    if (!Number.isFinite(sun.x) || !Number.isFinite(sun.y) || !Number.isFinite(sun.z)) return new T.Vector3(0, 0, 1);
    const len = sun.length();
    if (len > 0) sun.divideScalar(len);
    return sun;
  }
  private outputHeight(width: number,ratio:number) {
    if (!this.canvas.clientWidth || !this.canvas.clientHeight) {
      throw Error("Render viewport is hidden or zero-sized.");
    }
    const cw = this.canvas.clientWidth;
    const ch = this.canvas.clientHeight;
    const baseAspect = ch !== 0 ? cw / ch : 1;
    const safeRatio = Number.isFinite(ratio) && ratio > 0 ? ratio : baseAspect;
    const denom = safeRatio !== 0 ? safeRatio : 1;
    const height = Math.max(1,Math.round(width/denom));
    if (height > 8192) throw Error("PNG > 8192 px · reduce width or widen the render pane");
    return height;
  }
  guideMask() {
    return this.masked ? { tiles: this.tiles, maps: this.renderAtlas, assetBase: this.atlas.length / finishBytes } : undefined;
  }
  snapshot(width: number,ratio=this.frameRatio) {
    this.draw(performance.now());
    return this.frameInput(width, ratio);
  }
  private frameInput(width: number, ratio: number) {
    const height = this.outputHeight(width,ratio);
    const cam = cropped(this.current,this.canvas.clientWidth/this.canvas.clientHeight,ratio);
    const inv = project(cam).invert();
    const url = new URL(import.meta.env.BASE_URL + "tomo-render/tomo_render.js", document.baseURI).href;
    const params = new Float32Array([
      ...inv.elements,
      ...this.sunDirection().toArray(),
      2 ** (this.transition?.lens.ev ?? this.ev),
      Number(this.visible),
      width,
      height,
      cam instanceof T.PerspectiveCamera ? this.aperture : 0,
      this.focus,
      ...cam.getWorldDirection(new T.Vector3()).toArray(),
      this.style, this.metres,
    ]);
    return {
      width,
      height,
      edges: this.stroke && { stroke: this.stroke, mask: this.guideMask(), segments: this.scene.segments() },
      grading: this.grading,
      shadowsEnabled:this.shadowsEnabled,
      fixtures: this.fixtures,
      // Exports may outlive a later live-sync edit of the resident buffer.
      vertices: this.vertices.slice(),
      placements: this.placements,
      tiles: this.tiles,
      emission: this.emission,
      atlas: this.renderAtlas,
      assetBase: this.atlas.length / finishBytes,
      ...this.environment,
      url,
      params,
    };
  }
  async png(width: number,ratio=this.frameRatio, signal = new AbortController().signal) {
    this.outputHeight(width,ratio);
    this.draw(performance.now(), width,ratio);
    const input = this.frameInput(width, ratio);
    const blob = await new Promise<Blob>((resolve, reject) =>
      this.canvas.toBlob((b) => (b ? resolve(b) : reject(Error("PNG")))),
    );
    return inkedPng(blob, input, signal);
  }
  private disposed = false;
  dispose() {
    this.disposed = true;
    this.clearInk();
    cancelAnimationFrame(this.raf);
    this.controls.dispose();
    this.scene.dispose();
    this.stopDetail();
    this.gpu.free();
  }
}
