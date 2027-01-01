import {resolveRenderEnvironment} from "./environmentSync";
import type { Tomo3DNamedView as View } from "../core/projectIO";
import { enabled } from "../scenes/model";
import { neutral, type Atmosphere } from "./atmosphere";
import type { Shot } from "./studio";

export function participants(views: View[]) {
  return views.filter((v) => !v.scene?.excluded && enabled(v, "camera"));
}
export function pngName(index: number, name: string) {
  const safe = name
    .replace(/[\\/:*?"<>|]/g, "_")
    .trim()
    .slice(0, 96);
  return String(index + 1).padStart(3, "0") + "-" + safe + ".png";
}
export function sceneShot(base: Shot, v: View, aspect: number): Shot {
  const shot = { ...base, eye: v.position, target: v.target };
  const r = v.render;
  if (r) {
    shot.mm = r.mm;
    shot.vertical = r.vertical;
    if (enabled(v, "sun")) Object.assign(shot, { altitude: r.altitude, azimuth: r.azimuth, shadowsEnabled:r.shadowsEnabled??true });
    if (enabled(v, "render")) Object.assign(shot, { ev: r.ev, aperture: r.aperture, focus: r.focus });
  } else if(enabled(v,"sun")&&v.scene?.sun?.lighting){
    // A modeling-only named view stores its actual viewport solar state.
    Object.assign(shot,resolveRenderEnvironment(true,v.scene.sun.lighting,{...base,shadowsEnabled:base.shadowsEnabled??true}));
  }
  if (v.scene?.fov) shot.mm = 17.5 / (Math.tan((v.scene.fov * Math.PI) / 360) * aspect);
  return shot;
}

export function sceneAtmosphere(v: View, current: Atmosphere) {
  return enabled(v, "render") ? (v.scene?.atmosphere ?? neutral) : current;
}
