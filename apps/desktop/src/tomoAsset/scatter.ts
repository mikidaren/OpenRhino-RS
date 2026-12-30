import { Quaternion, Vector3 } from "three";
import type { Instance, Point } from "./archive";

export type Site = [Vector3, Vector3] | [Vector3, Vector3, Vector3];
export type ScatterOptions = {
  density: number;
  spacing: number;
  minScale: number;
  maxScale: number;
  spin: boolean;
  seed: number;
  align: boolean;
};
export type Sample = Pick<Instance, "point" | "plane" | "scale" | "angle">;

const MAX_REQUESTED = 100000;
const MAX_ATTEMPTS = 1000000;

// Use a separate stream for appearance so changing scale never changes the planting plan.
function random(seed: number) {
  let state = Number.isFinite(seed) ? Math.trunc(seed) : 0;
  state = state >>> 0;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

function isFinitePoint(value: unknown): value is Point {
  return Array.isArray(value) && value.length === 3 && value.every(Number.isFinite);
}

function clearance(distance: number, existing: Point[]) {
  if (!Number.isFinite(distance) || distance <= 0) return () => true;
  const cells = new Map<string, Vector3[]>();
  const cell = (value: number) => Math.floor(value / distance);
  function add(p: Vector3) {
    const key = [cell(p.x), cell(p.y), cell(p.z)].join(",");
    const bucket = cells.get(key);
    if (bucket) bucket.push(p);
    else cells.set(key, [p]);
  }
  const safeExisting = Array.isArray(existing)
    ? existing.filter(isFinitePoint)
    : [];
  for (const point of safeExisting) add(new Vector3(...point));
  return (p: Vector3) => {
    if (![p.x, p.y, p.z].every(Number.isFinite)) return false;
    const x = cell(p.x),
      y = cell(p.y),
      z = cell(p.z);
    for (let i = x - 1; i <= x + 1; i++)
      for (let j = y - 1; j <= y + 1; j++)
        for (let k = z - 1; k <= z + 1; k++) {
          const bucket = cells.get([i, j, k].join(","));
          if (bucket?.some((q) => p.distanceToSquared(q) < distance * distance)) return false;
        }
    add(p);
    return true;
  };
}

export function scatter(sites: Site[], unit: number, opts: ScatterOptions, existing: Point[]): { requested: number; samples: Sample[] } {
  if (!Array.isArray(sites) || !opts || typeof opts !== "object") {
    return { requested: 0, samples: [] as Sample[] };
  }
  if (!Number.isFinite(unit) || unit <= 0) {
    return { requested: 0, samples: [] as Sample[] };
  }
  const safeExisting = Array.isArray(existing) ? existing : [];
  let total = 0;
  const first = sites[0] as unknown;
  const area = Array.isArray(first) && first.length === 3;
  const pieces = sites
    .map((site) => {
      if (!Array.isArray(site) || (site.length !== 2 && site.length !== 3)) return null;
      const [origin, b, c] = site as [unknown, unknown, unknown?];
      if (!(origin instanceof Vector3) || !(b instanceof Vector3)) return null;
      const u = b.clone().sub(origin);
      const v = c instanceof Vector3 ? c.clone().sub(origin) : undefined;
      const normal = v ? u.clone().cross(v) : undefined;
      const weight = normal ? normal.length() / 2 : u.length();
      if (!Number.isFinite(weight) || weight <= 0) return null;
      if (![origin.x, origin.y, origin.z].every(Number.isFinite)) return null;
      if (![u.x, u.y, u.z].every(Number.isFinite)) return null;
      if (v && ![v.x, v.y, v.z].every(Number.isFinite)) return null;
      if (normal && ![normal.x, normal.y, normal.z].every(Number.isFinite)) return null;
      total += weight;
      return { origin, u, v, normal: normal && normal.length() > 0 ? normal.clone().normalize() : undefined, end: total, weight };
    })
    .filter((p): p is NonNullable<typeof p> => p !== null);
  if (pieces.length === 0) {
    return { requested: 0, samples: [] as Sample[] };
  }
  if (!Number.isFinite(total) || total <= 0) {
    return { requested: 0, samples: [] as Sample[] };
  }
  const density = Number.isFinite(opts.density) && opts.density > 0 ? opts.density : 0;
  const requestedRaw = Math.round(total * unit * (area ? unit : 1) * density);
  let requested = Number.isFinite(requestedRaw) ? requestedRaw : 0;
  if (requested < 0) requested = 0;
  requested = Math.min(requested, MAX_REQUESTED);

  const samples: Sample[] = [];
  const seed = Number.isFinite(opts.seed) ? opts.seed : 0;
  const place = random(seed),
    appearance = random(seed ^ 0x276b92fd);
  const spacing = Number.isFinite(opts.spacing) && opts.spacing > 0 ? opts.spacing : 0;
  const spacingDist = spacing / unit;
  const free = Number.isFinite(spacingDist) && spacingDist > 0 ? clearance(spacingDist, safeExisting) : () => true;
  const up = new Vector3(0, 0, 1);
  const attemptsRaw = area ? requested * 10 : requested;
  const attempts = Math.min(Number.isFinite(attemptsRaw) && attemptsRaw > 0 ? attemptsRaw : 0, MAX_ATTEMPTS);
  const minScaleRaw = Number.isFinite(opts.minScale) ? opts.minScale : 1;
  const maxScaleRaw = Number.isFinite(opts.maxScale) ? opts.maxScale : minScaleRaw;
  const minScale = Math.min(minScaleRaw, maxScaleRaw);
  const maxScale = Math.max(minScaleRaw, maxScaleRaw);
  const spin = opts.spin ? 1 : 0;
  for (let i = 0; i < attempts && samples.length < requested; i++) {
    const at = total * (area ? place() : (i + 0.5) / requested);
    const clampedAt = Math.min(Math.max(at, 0), total);
    let lo = 0,
      hi = pieces.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (pieces[mid].end <= clampedAt) lo = mid + 1;
      else hi = mid;
    }
    if (lo >= pieces.length) lo = pieces.length - 1;
    const { origin, u, v, normal, end, weight } = pieces[lo];
    const p = origin.clone();
    if (v) {
      let a = place(),
        b = place();
      if (a + b > 1) {
        a = 1 - a;
        b = 1 - b;
      }
      if (![a, b].every(Number.isFinite)) continue;
      p.addScaledVector(u, a).addScaledVector(v, b);
    } else {
      const denom = weight;
      if (!Number.isFinite(denom) || denom === 0) continue;
      const ratio = (clampedAt - (end - weight)) / denom;
      if (!Number.isFinite(ratio)) continue;
      p.addScaledVector(u, ratio);
    }
    if (![p.x, p.y, p.z].every(Number.isFinite)) continue;
    if (!free(p)) continue;
    const pose = new Quaternion();
    if (opts.align && normal) {
      pose.setFromUnitVectors(up, normal);
      if (![pose.x, pose.y, pose.z, pose.w].every(Number.isFinite)) continue;
    }
    const scale = minScale + (maxScale - minScale) * appearance();
    if (!Number.isFinite(scale)) continue;
    samples.push({
      point: p.toArray() as Instance["point"],
      plane: pose.toArray() as Instance["plane"],
      angle: 360 * appearance() * spin,
      scale,
    });
  }
  return { requested, samples };
}