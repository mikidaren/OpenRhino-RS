import { Vector3, Quaternion, MathUtils, PerspectiveCamera } from "three";
import type { PaneState } from "../viewport/cameraController";
import type { Tomo3DNamedView as View } from "../core/projectIO";
export function pose({ camera: c, target, preset }: PaneState) {
  const position = c.position.toArray();
  const distance = c.position.distanceTo(target);
  const fov = c instanceof PerspectiveCamera ? c.getEffectiveFOV() : undefined;
  const height =
    c instanceof PerspectiveCamera
      ? 2 * distance * Math.tan(MathUtils.degToRad(c.getEffectiveFOV() / 2))
      : (c.top - c.bottom) / c.zoom;
  return { position, target: target.toArray(), preset, fov, height };
}
export function flight(from: ReturnType<typeof pose>, v: View, p: PaneState) {
  const c = p.camera;
  const a = new Vector3(...from.position).sub(new Vector3(...from.target));
  const b = new Vector3(...v.position).sub(new Vector3(...v.target));
  const start = a.length(),
    end = b.length();
  const rotation = new Quaternion().setFromUnitVectors(a.normalize(), b.normalize());
  const target = new Vector3(...v.target);
  const fov =
    v.scene?.fov ??
    (v.render
      ? MathUtils.radToDeg(2 * Math.atan(17.5 / (v.render.mm * (c instanceof PerspectiveCamera ? c.aspect : 1))))
      : (from.fov ?? 45));
  const finalHeight = v.scene?.height ?? 2 * end * Math.tan(MathUtils.degToRad(fov / 2));
  return (progress: number) => {
    const t = MathUtils.smoothstep(progress, 0, 1);
    const d = MathUtils.lerp(start, end, t);
    p.target.fromArray(from.target).lerp(target, t);
    c.position.copy(a).applyQuaternion(new Quaternion().slerp(rotation, t)).multiplyScalar(d).add(p.target);
    const h = MathUtils.lerp(from.height, finalHeight, t);
    if (c instanceof PerspectiveCamera) {
      c.zoom = 1;
      c.fov = MathUtils.radToDeg(2 * Math.atan2(h, 2 * d));
    } else c.zoom = (c.top - c.bottom) / h;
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
  dest.height = Math.min(160, Math.round((192 * src.height) / src.width));
  dest.getContext("2d")!.drawImage(src, 0, 0, dest.width, dest.height);
  return dest;
}
