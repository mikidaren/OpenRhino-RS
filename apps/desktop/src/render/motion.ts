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
  const { frames, kind } = config;
  const keys = kind === "tour" ? views.map((v) => sceneShot(base, v, aspect)) : [];
  const curve = (k: "eye" | "target") => new CatmullRomCurve3(keys.map((s) => new Vector3(...s[k])));
  const eyes = curve("eye"),
    targets = curve("target");
  const arm = new Vector3(...base.eye).sub(center);
  const axis = new Vector3(0, 0, 1);
  if (kind === "turn" && Math.hypot(arm.x, arm.y) < 1e-6) arm.x = arm.length() || 1;
  return Array.from({ length: frames }, (_, i) => {
    const t = i / (frames - 1);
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
      const u = t * (keys.length - 1),
        j = Math.min(keys.length - 2, Math.floor(u)),
        f = u - j;
      shot.eye = eyes.getPoint(t).toArray();
      shot.target = targets.getPoint(t).toArray();
      for (const k of ["mm", "focus", "aperture", "ev"] as const)
        shot[k] = keys[j][k] * (1 - f) + keys[j + 1][k] * f;
    }
    return {
      view: { id: name, name, createdAt: 0, position: shot.eye, target: shot.target },
      style,
      shot,
      solar: kind === "day" ? { ...solar!, minutes: 420 + 690 * t } : undefined,
    };
  });
}
