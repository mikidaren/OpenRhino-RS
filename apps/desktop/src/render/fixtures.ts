import { Color, Vector3 } from "three";
import type { SceneLight } from "../viewport/lights";
import { enabled } from "../scenes/model";
import type { Tomo3DNamedView } from "../core/projectIO";

const kind = { PointLight: 1, Spotlight: 2, RectangularLight: 3 };
export function sceneFixtures(view: Tomo3DNamedView, current: readonly SceneLight[]) {
  return enabled(view, "lights") ? (view.scene?.lights ?? current) : current;
}

// Four RGBA texels per fixture, also the Still worker's scalar input.
// Scene geometry is in world metres, regardless of document display units.
// Legacy rhino lights use relative intensity. Use 600 lm per intensity
// unit and 100 lux per renderer linear unit for continuous exposure.
export function packFixtures(lights: readonly SceneLight[]) {
  const result: number[] = [];
  for (const light of lights) {
    if (!light.enabled || light.intensity <= 0 || !(light.kind in kind)) continue;
    const type = kind[light.kind as keyof typeof kind];
    const position = new Vector3(...light.position);
    const direction = new Vector3(...light.target).sub(position).normalize();
    if (type > 1 && direction.lengthSq() === 0) direction.set(0, 0, -1);
    const halfAngle = (Math.min(89, light.angleDeg) * Math.PI) / 180;
    const outer = Math.cos(halfAngle);
    const inner = Math.cos(halfAngle * 0.7);
    // Integral of the spot's smoothstep falloff across the cone.
    const solidAngle = type === 2 ? Math.PI * (2 - inner - outer) : type === 3 ? Math.PI : 4 * Math.PI;
    const lumens = light.photometry?.lumens ?? light.intensity * 600;
    const power = lumens / (100 * solidAngle);
    const color = new Color(light.color).multiplyScalar(power);
    const size = light.photometry?.size;
    const width = type !== 3 ? 0 : size ? size[0] : Math.max(1, light.distance || 24);
    const height = type !== 3 ? 0 : size ? size[1] : Math.max(1, width * 0.6);
    result.push(...light.position, type, ...direction.toArray(), outer, ...color.toArray(), inner,
      width, height, type === 3 ? 0 : light.distance, Number(light.castShadow));
  }
  return new Float32Array(result);
}
