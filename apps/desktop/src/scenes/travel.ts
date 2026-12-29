import { Vector3, Quaternion, MathUtils, PerspectiveCamera } from "three";
import type { PaneState } from "../viewport/cameraController";
import type { Tomo3DNamedView as View } from "../core/projectIO";
export function pose({ camera: c, target, preset }: PaneState) {
  const position = c.position.toArray();
  const distance = c.position.distanceTo(target);
  const fov = c instanceof PerspectiveCamera ? c.getEffectiveFOV() : undefined;
  const zoom = c instanceof PerspectiveCamera ? 1 : c.zoom || 1;
  const span = c instanceof PerspectiveCamera ? 0 : c.top - c.bottom;
  const height =
    c instanceof PerspectiveCamera
      ? 2 * distance * Math.tan(MathUtils.degToRad((c.getEffectiveFOV() || 45) / 2))
      : span / zoom;
  return { position, target: target.toArray(), preset, fov, height };
}
export function flight(from: ReturnType<typeof pose>, v: View, p: PaneState) {
  const c = p.camera;
  const a = new Vector3(...from.position).sub(new Vector3(...from.target));
  const b = new Vector3(...v.position).sub(new Vector3(...v.target));
  const start = a.length(),
    end = b.length();
  if (a.lengthSq() === 0) a.set(0, 0, 1);
  if (b.lengthSq() === 0) b.set(0, 0, 1);
  const rotation = new Quaternion().setFromUnitVectors(a.clone().normalize(), b.clone().normalize());
  const target = new Vector3(...v.target);
  const aspect = c instanceof PerspectiveCamera ? c.aspect || 1 : 1;
  const renderMm = v.render?.mm;
  const fov =
    v.scene?.fov ??
    (v.render && renderMm && Number.isFinite(renderMm) && renderMm !== 0
      ? MathUtils.radToDeg(2 * Math.atan(17.5 / (renderMm * aspect)))
      : (from.fov ?? 45));
  const safeFov = Number.isFinite(fov) && fov > 0 ? fov : 45;
  const finalHeight = v.scene?.height ?? 2 * end * Math.tan(MathUtils.degToRad(safeFov / 2));
  // keep a as a unit direction for the interpolation below
  a.normalize();
  return (progress: number) => {
    const t = MathUtils.smoothstep(progress, 0, 1);
    const d = MathUtils.lerp(start, end, t);
    p.target.fromArray(from.target).lerp(target, t);
    c.position.copy(a).applyQuaternion(new Quaternion().slerp(rotation, t)).multiplyScalar(d).add(p.target);
    const h = MathUtils.lerp(from.height, finalHeight, t);
    if (c instanceof PerspectiveCamera) {
      c.zoom = 1;
      c.fov = d === 0 ? safeFov : MathUtils.radToDeg(2 * Math.atan2(Math.abs(h) || safeFov, 2 * d));
      if (!Number.isFinite(c.fov) || c.fov <= 0) c.fov = safeFov;
    } else {
      const span = c.top - c.bottom;
      c.zoom = (span || 1) / (Math.abs(h) || 1);
      if (!Number.isFinite(c.zoom) || c.zoom === 0) c.zoom = 1;
    }
    c.updateProjectionMatrix();
    p.controls.target.copy(p.target);
    c.lookAt(p.target);
    p.controls.update();
    c.updateMatrixWorld();
  };
}
export function thumbnail(src: HTMLCanvasElement) {
  const dest = document.createElement("canvas");
  dest.width = 192;
  const ratioHeight = src.width ? Math.round((192 * src.height) / src.width) : 120;
  dest.height = Math.max(1, Math.min(160, ratioHeight || 120));
  const ctx = dest.getContext("2d");
  if (ctx) ctx.drawImage(src, 0, 0, dest.width, dest.height);
  return dest;
}
