import { Box3, CatmullRomCurve3, Vector3 } from "three";
import type { Tomo3DNamedView as View } from "../core/projectIO";
import type { Shot, Studio } from "./studio";
import type { Solar } from "./solar";
import type { FrameTask } from "./matrix";
import { sceneShot } from "./sequence";

export type Motion = { kind: "turn" | "tour" | "day"; frames: number; fps: number; webm: boolean };
export function pivot(studio: Studio, body?: string) {
  const box = new Box3();
  if (body) for (const [mesh, id] of studio.scene.ids) if (id.bodyId === body) box.expandByObject(mesh);
  return box.isEmpty() ? studio.center.clone() : box.getCenter(new Vector3());
}

export function timeline(
  config: Motion,
  base: Shot,
  style: number,
  center: Vector3,
  views: View[],
  aspect: number,
  solar?: Solar,
): FrameTask[] {
  const frames = Number.isFinite(config?.frames) && config.frames > 0 ? Math.floor(config.frames) : 0;
  if (frames <= 0 || !base || !center) return [];
  const kind = config?.kind;
  const safeViews = Array.isArray(views) ? views : [];
  const keys = kind === "tour" ? safeViews.map((v) => sceneShot(base, v, Number.isFinite(aspect) ? aspect : 1)) : [];
  const eyes = keys.length >= 2 ? new CatmullRomCurve3(keys.map((s) => new Vector3(...s.eye))) : null;
  const targets = keys.length >= 2 ? new CatmullRomCurve3(keys.map((s) => new Vector3(...s.target))) : null;
  const arm = new Vector3(...base.eye).sub(center);
  const axis = new Vector3(0, 0, 1);
  if (kind === "turn" && Math.hypot(arm.x, arm.y) < 1e-6) arm.x = arm.length() || 1;
  return Array.from({ length: frames }, (_, i) => {
    const t = frames === 1 ? 0 : i / (frames - 1);
    const name = String(i + 1).padStart(6, "0");
    const shot = { ...base };
    if (kind === "turn") {
      // The loop closes on frame zero, never duplicate it at the end.
      shot.eye = arm
        .clone()
        .applyAxisAngle(axis, (2 * Math.PI * i) / frames)
        .add(center)
        .toArray();
      shot.target = center.toArray();
    } else if (kind === "tour") {
      if (keys.length === 0) {
        shot.eye = base.eye;
        shot.target = base.target;
      } else if (keys.length === 1) {
        shot.eye = keys[0].eye;
        shot.target = keys[0].target;
        for (const k of ["mm", "focus", "aperture", "ev"] as const) shot[k] = keys[0][k];
      } else {
        const u = t * (keys.length - 1),
          j = Math.min(keys.length - 2, Math.floor(u)),
          f = u - j;
        shot.eye = eyes!.getPoint(t).toArray();
        shot.target = targets!.getPoint(t).toArray();
        const a = Math.min(Math.max(j, 0), keys.length - 2);
        for (const k of ["mm", "focus", "aperture", "ev"] as const)
          shot[k] = keys[a][k] * (1 - f) + keys[a + 1][k] * f;
      }
    }
    return {
      view: { id: name, name, createdAt: 0, position: shot.eye, target: shot.target },
      style,
      shot,
      solar: kind === "day" ? (solar ? { ...solar, minutes: 420 + 690 * t } : undefined) : undefined,
    };
  });
}