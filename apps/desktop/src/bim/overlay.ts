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

function safeOpacity(opacity: unknown) {
  return typeof opacity === "number" && Number.isFinite(opacity) ? opacity : 1;
}

function asMap(colors: unknown) {
  return colors instanceof Map ? colors : new Map();
}

export function mountOverlay(
  colors: Map<string, string> | unknown,
  ghosts: Item[] | unknown,
  opacity: unknown,
) {
  const colorMap = asMap(colors);
  const ghostList = Array.isArray(ghosts) ? ghosts : [];
  const op = safeOpacity(opacity);
  return (root: Group) => {
    const palette = new Map<string, MeshPhongMaterial>();
    function tint(color: unknown) {
      const c = typeof color === "string" ? color : String(color ?? "");
      if (!palette.has(c))
        palette.set(
          c,
          new MeshPhongMaterial({
            color: c,
            side: DoubleSide,
            transparent: op < 1,
            opacity: c === neutral ? op * 0.6 : op,
            depthWrite: op === 1 && c !== neutral,
            shininess: 12,
          }),
        );
      return palette.get(c)!;
    }
    for (const color of new Set(colorMap.values())) tint(color);
    const totalPositions = ghostList.reduce((n, i) => {
      const c = (i as { cache?: unknown })?.cache as { positions?: unknown };
      const positions = Array.isArray(c?.positions) ? c.positions : [];
      if (!positions.every((p) => Array.isArray(p) && p.length >= 3 && (p as unknown[]).slice(0, 3).every(Number.isFinite)))
        return n;
      return n + positions.length;
    }, 0);
    const totalIndices = ghostList.reduce((n, i) => {
      const c = (i as { cache?: unknown })?.cache as { indices?: unknown; positions?: unknown };
      const indices = Array.isArray(c?.indices) ? c.indices : [];
      const positions = Array.isArray(c?.positions) ? c.positions : [];
      if (
        !indices.every(
          (k) =>
            Number.isInteger(k) &&
            (k as number) >= 0 &&
            (k as number) < positions.length,
        )
      )
        return n;
      return n + indices.length;
    }, 0);
    const points = new Float32Array(3 * totalPositions);
    const indicesArr = new Uint32Array(totalIndices);
    let v = 0,
      f = 0;
    for (const g of ghostList) {
      const cache = (g as { cache?: unknown })?.cache as
        | {
            positions?: unknown;
            indices?: unknown;
            placement?: unknown;
          }
        | undefined;
      if (!cache || typeof cache !== "object") continue;
      const positions = Array.isArray(cache.positions) ? cache.positions : [];
      const idxs = Array.isArray(cache.indices) ? cache.indices : [];
      if (!positions.length || !idxs.length) continue;
      if (
        !positions.every(
          (p) =>
            Array.isArray(p) &&
            p.length >= 3 &&
            (p as unknown[]).slice(0, 3).every(Number.isFinite),
        )
      )
        continue;
      if (
        !idxs.every(
          (k) =>
            Number.isInteger(k) &&
            (k as number) >= 0 &&
            (k as number) < positions.length,
        )
      )
        continue;
      const placement = cache.placement as
        | { origin?: any; x_axis?: any; y_axis?: any; normal?: any }
        | undefined;
      if (!placement) continue;
      const o = placement.origin,
        x = placement.x_axis,
        y = placement.y_axis,
        z = placement.normal;
      if (!o || !x || !y || !z) continue;
      if (
        !["x", "y", "z"].every(
          (k) =>
            Number.isFinite(o[k]) &&
            Number.isFinite(x[k]) &&
            Number.isFinite(y[k]) &&
            Number.isFinite(z[k]),
        )
      )
        continue;
      const offset = v / 3;
      for (const [a, b, c] of positions as [number, number, number][]) {
        points[v++] = o.x + a * x.x + b * y.x + c * z.x;
        points[v++] = o.y + a * x.y + b * y.y + c * z.y;
        points[v++] = o.z + a * x.z + b * y.z + c * z.z;
      }
      for (const i of idxs as number[]) indicesArr[f++] = offset + i;
    }
    const geometry = new BufferGeometry();
    geometry.setAttribute("position", new BufferAttribute(points, 3));
    geometry.setIndex(new BufferAttribute(indicesArr, 1));
    try {
      geometry.computeVertexNormals();
    } catch {
      /* ignore */
    }
    const mesh = new Mesh(geometry, tint(removed));
    mesh.raycast = () => {};
    if (root && f) root.add(mesh);
    return {
      surface: (id: unknown) =>
        palette.get(colorMap.get(String(id ?? "")) ?? ""),
      clip(planes: Plane[]) {
        if (!Array.isArray(planes)) return;
        for (const m of palette.values()) {
          m.clippingPlanes = planes;
          m.needsUpdate = true;
        }
      },
      dispose() {
        try {
          mesh.removeFromParent();
        } catch {
          /* ignore */
        }
        try {
          geometry.dispose();
        } catch {
          /* ignore */
        }
        for (const m of palette.values()) {
          try {
            m.dispose();
          } catch {
            /* ignore */
          }
        }
      },
    };
  };
}
