import type { Photometry } from "../render/photometry";

/** Persistent host-document light metadata. All coordinates and lengths use
 * the same world-space units as native geometry; the viewport is a consumer. */
export type SceneLightKind =
  | "PointLight"
  | "Spotlight"
  | "DirectionalLight"
  | "LinearLight"
  | "RectangularLight";

export const SCENE_LIGHT_KINDS: SceneLightKind[] = [
  "PointLight",
  "Spotlight",
  "DirectionalLight",
  "LinearLight",
  "RectangularLight",
];

export interface SceneLight {
  id: string;
  name: string;
  kind: SceneLightKind;
  position: [number, number, number];
  target: [number, number, number];
  color: string;
  intensity: number;
  distance: number;
  angleDeg: number;
  enabled: boolean;
  castShadow: boolean;
  photometry?: Photometry;
  /** Real emitting dimensions and orientation for authored linear/area lights.
   * Older projects omit these; the renderer preserves its legacy size fallback. */
  width?: number;
  height?: number;
  up?: [number, number, number];
  /** Layer follows the CAD object layer name/path contract. */
  layer?: string;
  /** Stable native layer ID, when one is available. */
  layerId?: string;
  hidden?: boolean;
  locked?: boolean;
}

const KIND_DEFAULTS: Record<SceneLightKind, Omit<SceneLight, "id" | "name">> = {
  PointLight: {
    kind: "PointLight",
    position: [0, 0, 30],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 1.2,
    distance: 0,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
  Spotlight: {
    kind: "Spotlight",
    position: [0, -20, 40],
    target: [0, 0, 0],
    color: "#fff2df",
    intensity: 2,
    distance: 0,
    angleDeg: 35,
    enabled: true,
    castShadow: true,
  },
  DirectionalLight: {
    kind: "DirectionalLight",
    position: [40, -30, 60],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2.2,
    distance: 0,
    angleDeg: 45,
    enabled: true,
    castShadow: true,
  },
  LinearLight: {
    kind: "LinearLight",
    position: [0, -15, 35],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2,
    distance: 24,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
  RectangularLight: {
    kind: "RectangularLight",
    position: [0, -15, 35],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2,
    distance: 24,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
};

let lightSeq = 0;

export function createSceneLight(
  kind: SceneLightKind,
  overrides: Partial<SceneLight> = {},
): SceneLight {
  lightSeq += 1;
  const base = KIND_DEFAULTS[kind];
  const finiteOr = (v: number | undefined, fallback: number): number =>
    typeof v === "number" && Number.isFinite(v) ? v : fallback;
  const vec3 = (
    v: [number, number, number] | undefined,
    fallback: [number, number, number],
  ): [number, number, number] =>
    v && v.every((n) => Number.isFinite(n)) ? [v[0], v[1], v[2]] : [...fallback];
  return {
    ...base,
    ...overrides,
    id: overrides.id && overrides.id.length > 0 ? overrides.id : `light_${Date.now()}_${lightSeq}`,
    name: overrides.name && overrides.name.trim().length > 0 ? overrides.name : `${kind} ${lightSeq}`,
    kind,
    position: vec3(overrides.position, base.position),
    target: vec3(overrides.target, base.target),
    color: overrides.color && overrides.color.trim().length > 0 ? overrides.color : base.color,
    intensity: Math.max(0, finiteOr(overrides.intensity, base.intensity)),
    distance: Math.max(0, finiteOr(overrides.distance, base.distance)),
    angleDeg: Math.min(179, Math.max(1, finiteOr(overrides.angleDeg, base.angleDeg))),
    enabled: overrides.enabled ?? base.enabled,
    castShadow: overrides.castShadow ?? base.castShadow,
    ...(overrides.width !== undefined ? {width:positiveLength(overrides.width)} : {}),
    ...(overrides.height !== undefined ? {height:positiveLength(overrides.height)} : {}),
    ...(overrides.up !== undefined ? {up:unitVector(overrides.up)} : {}),
    layer: typeof overrides.layer === "string" && overrides.layer.trim() ? overrides.layer : "Default",
    hidden: overrides.hidden === true,
    locked: overrides.locked === true,
  };
}

function positiveLength(value: number): number | undefined {
  return Number.isFinite(value) && value > 0 ? value : undefined;
}

function unitVector(value: [number,number,number]): [number,number,number] | undefined {
  if (!value.every(Number.isFinite)) return undefined;
  const length=Math.hypot(...value);
  return length > 0 ? [value[0]/length,value[1]/length,value[2]/length] : undefined;
}

/** Translate the actual source and aim together; neither geometry nor direction changes. */
export function translateSceneLight(light: SceneLight,[dx,dy,dz]: [number,number,number]): SceneLight {
  const shift=([x,y,z]: [number,number,number]): [number,number,number] => [x+dx,y+dy,z+dz];
  return {...light,position:shift(light.position),target:shift(light.target)};
}
