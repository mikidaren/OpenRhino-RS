import {
  BufferGeometry,
  BufferAttribute,
  Mesh,
  DoubleSide,
  MeshPhongMaterial,
  type Plane,
  type Group,
} from "three";
import type { Item } from "./index";
export const neutral = "#d2d6db",
  added = "#12bedb",
  removed = "#ff7355";
export function mountOverlay(
  colors: Map<string, string>,
  ghosts: Item[],
  opacity: number,
) {
  return (root: Group) => {
    const palette = new Map<string, MeshPhongMaterial>();
    function tint(color: string) {
      if (!palette.has(color))
        palette.set(
          color,
          new MeshPhongMaterial({
            color,
            side: DoubleSide,
            transparent: opacity < 1,
            opacity: color === neutral ? opacity * 0.6 : opacity,
            depthWrite: opacity === 1 && color !== neutral,
            shininess: 12,
          }),
        );
      return palette.get(color)!;
    }
    for (const color of new Set(colors.values())) tint(color);
    const points = new Float32Array(
      3 * ghosts.reduce((n, i) => n + (i.cache?.positions.length ?? 0), 0),
    );
    const indices = new Uint32Array(
      ghosts.reduce((n, i) => n + (i.cache?.indices.length ?? 0), 0),
    );
    let v = 0,
      f = 0;
    for (const { cache } of ghosts) {
      if (!cache) continue;
      const offset = v / 3;
      const { origin: o, x_axis: x, y_axis: y, normal: z } = cache.placement;
      for (const [a, b, c] of cache.positions) {
        points[v++] = o.x + a * x.x + b * y.x + c * z.x;
        points[v++] = o.y + a * x.y + b * y.y + c * z.y;
        points[v++] = o.z + a * x.z + b * y.z + c * z.z;
      }
      for (const i of cache.indices) indices[f++] = offset + i;
    }
    const geometry = new BufferGeometry();
    geometry.setAttribute("position", new BufferAttribute(points, 3));
    geometry.setIndex(new BufferAttribute(indices, 1));
    geometry.computeVertexNormals();
    const mesh = new Mesh(geometry, tint(removed));
    mesh.raycast = () => {};
    if (f) root.add(mesh);
    return {
      surface: (id: string) => palette.get(colors.get(id) ?? ""),
      clip(planes: Plane[]) {
        for (const m of palette.values()) {
          m.clippingPlanes = planes;
          m.needsUpdate = true;
        }
      },
      dispose() {
        mesh.removeFromParent();
        geometry.dispose();
        for (const m of palette.values()) m.dispose();
      },
    };
  };
}
