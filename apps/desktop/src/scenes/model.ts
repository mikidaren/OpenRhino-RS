import { validAtmosphere, type Atmosphere } from "../render/atmosphere";
import type { CameraPreset, DisplayMode, RhinoOptionsState } from "../types/blueprint";
import type { CPlaneState } from "../viewport/cplane";
import type { SceneLight } from "../viewport/lights";
import type { ClippingPlaneConfig } from "../viewport/controlPoints";
import {readSkyEnvironment,type SkyEnvironment} from "../render/weather";
import type { SunStudyState } from "../rhino/sunStudy";
import type { Tomo3DNamedView as View } from "../core/projectIO";

export const labels = {
  camera: ["相机位置与镜头", "Camera & lens"],
  layers: ["可见图层", "Visible tags"],
  objects: ["隐藏对象", "Hidden objects"],
  sections: ["活动剖面", "Active sections"],
  style: ["显示样式", "Display style"],
  sun: ["阴影与日照", "Shadows & sun"],
  axes: ["坐标轴", "Axes"],
  sky: ["HDRI 天空", "HDRI sky"],
  render: ["曝光与景深", "Exposure & DOF"],
  lights: ["灯光", "Lights"],
  quality: ["渲染方式", "Render mode"],
};
export type Key = keyof typeof labels;
export const keys = Object.keys(labels) as Key[];
export type Visibility = { layers?: Record<string, boolean>; objects?: Record<string, boolean> };
export type SceneData = Visibility & {
  mask: Key[];
  folder?: string;
  description?: string;
  excluded?: boolean;
  thumbnail?: string;
  preset?: CameraPreset;
  height?: number;
  fov?: number;
  sections?: { plane: ClippingPlaneConfig; enabled: Record<string, boolean> };
  style?: DisplayMode;
  sun?: { state: SunStudyState; lighting: RhinoOptionsState["render"] & { physicalSun?: import("../render/solar").Solar; designOptions?: import("./options").DesignOption[] } };
  axes?: CPlaneState;
  sky?: SkyEnvironment;
  lights?: SceneLight[];
  quality?: boolean;
  atmosphere?: Atmosphere;
};
export function enabled(v: View, k: Key) {
  return v.scene
    ? v.scene.mask.includes(k)
    : k === "camera" || (!!v.render && ["sky", "render", "sun"].includes(k));
}
export function reorder(views: View[], id: string, index: number) {
  const from = views.findIndex((x) => x.id === id);
  if (from === -1) return views.slice();
  const list = views.slice();
  const [v] = list.splice(from, 1);
  if (v === undefined) return views.slice();
  list.splice(Math.max(0, Math.min(index, list.length)), 0, v);
  return list;
}
export function nextView(views: View[], id: string, loop: boolean) {
  const i = id ? views.findIndex((v) => v.id === id) : -1;
  const included = (v: View) => !v.scene?.excluded;
  if (id && i === -1) return undefined;
  return views.slice(i + 1).find(included) ?? (loop ? views.find(included) : undefined);
}
export function readScene(raw: unknown): SceneData | undefined {
  const s = raw as SceneData;
  if (!Array.isArray(s?.mask)) return;
  const data = { ...s, mask: s.mask.filter((k) => keys.includes(k)) };
  if (!/^data:image\/jpeg;base64,[a-zA-Z0-9+/=]+$/.test(String(s.thumbnail ?? ""))) delete data.thumbnail;
  if (!["perspective", "top", "bottom", "left", "right", "front", "back", "isometric"].includes(String(s.preset)))
    delete data.preset;
  if (s.atmosphere && !validAtmosphere(s.atmosphere)) delete data.atmosphere;
  if(s.sky){const sky=readSkyEnvironment(s.sky);if(sky)data.sky=sky;else delete data.sky;}
  if (s.sections && (!s.sections.enabled || !s.sections.plane)) delete data.sections;
  for (const key of ["folder", "description"] as const) if (typeof s[key] !== "string") delete data[key];
  return data;
}

// Store differences only. A later layer command can immediately change any
// property which the scene and the live document already agree on.
export function differences(saved: Record<string, boolean> | undefined, base: Record<string, boolean>) {
  const changed = Object.entries(base).filter(
    ([id, visible]) => typeof saved?.[id] === "boolean" && saved[id] !== visible,
  );
  return changed.length ? Object.fromEntries(changed.map(([id]) => [id, saved![id]])) : undefined;
}
