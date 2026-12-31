import type { DraftingAnnotation } from "../viewport/drafting";
import type { SceneLight } from "../viewport/lights";
import type { Vec3 } from "../types/blueprint";
type Pt = [number, number, number];

export function translateSceneLight(light: SceneLight, [dx, dy, dz]: Pt): SceneLight {
  const shift = ([x, y, z]: Pt): Pt => [x + dx, y + dy, z + dz];
  return { ...light, position: shift(light.position), target: shift(light.target) };
}

export function translateAnnotation(annotation: DraftingAnnotation, [dx, dy, dz]: Pt): DraftingAnnotation {
  const shift = ({x, y, z}: Vec3): Vec3 => ({x:x+dx, y:y+dy, z:z+dz});
  const shifted = {...annotation};
  const record = shifted as unknown as Record<string, unknown>;
  for (const key of ["position", "insertion", "p1", "p2", "vertex", "center", "point", "baseline"]) {
    const value = record[key];
    if (value && typeof value === "object" && "x" in value) record[key] = shift(value as Vec3);
  }
  for (const key of ["points", "boundary"]) {
    const value = record[key];
    if (Array.isArray(value)) record[key] = (value as Vec3[]).map(shift);
  }
  return shifted;
}
