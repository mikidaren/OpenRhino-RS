import type { CadCalibrationSource, RawCadCalibrationEndpoint } from "./calibrateCadByKnownLength";

type XY = readonly [number, number];
type Endpoint = RawCadCalibrationEndpoint;
type Entry = { id: string; endpoint: Endpoint };
export const CAD_ENDPOINT_RADIUS_CSS_PX = 8;
export const MAX_CAD_APERTURE_ENDPOINTS = 100_000;

/** Top orthographic, +X right, +Y up. Positions and dimensions are
 * viewport-local CSS pixels, never canvas device pixels. */
export type CadRawTopView = Readonly<{
  cssWidth: number;
  cssHeight: number;
  cssPxPerRawUnit: number;
}> & (
  | Readonly<{ centerRawXY: XY; rawAnchorXY?: never; anchorCssXY?: never }>
  // Map a caller-certified original raw point to its real CSS position.
  // Do not synthesize a world centre by adding a tiny offset at survey scale.
  | Readonly<{ rawAnchorXY: XY; anchorCssXY: XY; centerRawXY?: never }>
);

export type CadEndpointPick = Readonly<{
  kind: "unique";
  id: string;
  endpoint: Endpoint;
  markerCssXY: XY;
}>;
type QueryResult = CadEndpointPick | Readonly<{ kind: "none" | "ambiguous" | "invalid-view" }>;
type PairResult =
  | Readonly<{ ok: true; endpoints: readonly [Endpoint, Endpoint] }>
  | Readonly<{ ok: false; reason: "foreign-pick" | "same-line" | "same-raw-xy" }>;
export type CadEndpointAperture = Readonly<{
  query(view: CadRawTopView, pointerCssXY: XY, radiusCssPx?: number): QueryResult;
  pair(first: CadEndpointPick, second: CadEndpointPick): PairResult;
}>;

function validSource(source: CadCalibrationSource) {
  return !!source && typeof source.id === "string" && /^[a-zA-Z0-9_.-]{1,96}$/.test(source.id) &&
    typeof source.sha256 === "string" && /^[0-9a-f]{64}$/i.test(source.sha256);
}
function finiteXY(p: unknown): p is XY {
  return Array.isArray(p) && p.length === 2 && Number.isFinite(p[0]) && Number.isFinite(p[1]);
}
function validEndpoint(p: Endpoint, source: CadCalibrationSource) {
  return !!p && p.space === "dxf-model-wcs-raw" && validSource(p.source) &&
    p.source.id === source.id && p.source.sha256.toLowerCase() === source.sha256 &&
    (p.endpoint === 0 || p.endpoint === 1) && Array.isArray(p.entityPath) && p.entityPath.length > 0 &&
    p.entityPath.length <= 32 && [...p.entityPath].every(i => Number.isSafeInteger(i) && i >= 0) &&
    Array.isArray(p.position) && p.position.length === 3 &&
    Number.isFinite(p.position[0]) && Number.isFinite(p.position[1]) && Number.isFinite(p.position[2]);
}

/** Binary search in pixels on a monotonic projected axis. This avoids
 * converting the aperture to raw bounds that round inward at survey
 * origins. Neither zoom nor pan rebuilds the index. */
function range(rows: readonly Entry[], project: (r: Entry) => number, min: number, max: number) {
  function bound(lo: number, hi: number, value: number, upper: boolean) {
    while (lo < hi) {
      const i = lo + Math.floor((hi - lo) / 2), pixel = project(rows[i]);
      if (pixel < value || (upper && pixel === value)) lo = i + 1;
      else hi = i;
    }
    return lo;
  }
  const first = bound(0, rows.length, min, false);
  return { first, last: bound(first, rows.length, max, true) };
}
function canonical(n: number) { return n === 0 ? 0 : n; }

function topAxes(view: CadRawTopView) {
  if (!view) return null;
  const { cssWidth: w, cssHeight: h, cssPxPerRawUnit: scale } = view;
  if (![w, h, scale].every(n => n > 0 && Number.isFinite(n))) return null;
  if (view.centerRawXY !== undefined && (view.rawAnchorXY !== undefined || view.anchorCssXY !== undefined)) return null;
  const raw = view.rawAnchorXY ?? view.centerRawXY;
  const css = view.rawAnchorXY !== undefined ? view.anchorCssXY : [w*.5, h*.5];
  if (!finiteXY(raw) || !finiteXY(css)) return null;
  return { w, h, scale, raw, css };
}

/** Exact same fixed Top projection as the aperture query. */
export function projectCadTopEndpoint(view: CadRawTopView, raw: XY): XY | null {
  const axes = topAxes(view);
  if (!axes || !finiteXY(raw)) return null;
  const x = axes.css[0] + (raw[0] - axes.raw[0])*axes.scale;
  const up = (axes.h - axes.css[1]) + (raw[1] - axes.raw[1])*axes.scale;
  const y = axes.h - up;
  return Number.isFinite(x) && Number.isFinite(y) ? [x,y] : null;
}

/** Build from caller-verified original LINE starts/ends, NOT render
 * vertices, segment midpoints, polygon closures or clipped fragments.
 * Copies one source-bound snapshot. Null means malformed, conflicting,
 * foreign or oversized evidence. */
export function buildCadEndpointAperture(
  incoming: CadCalibrationSource, endpoints: readonly Endpoint[],
): CadEndpointAperture | null {
  if (!validSource(incoming) || !Array.isArray(endpoints) || endpoints.length > MAX_CAD_APERTURE_ENDPOINTS) return null;
  const source = Object.freeze({ id: incoming.id, sha256: incoming.sha256.toLowerCase() });
  const entries: Entry[] = [], ids = new Set<string>();
  for (const input of endpoints) {
    if (!validEndpoint(input, source)) return null;
    const entityPath = Object.freeze([...input.entityPath]);
    const position = Object.freeze([
      canonical(input.position[0]), canonical(input.position[1]), canonical(input.position[2]),
    ] as const);
    const id = JSON.stringify([source.id, source.sha256, entityPath, input.endpoint]);
    if (ids.has(id)) return null;
    ids.add(id);
    entries.push({ id, endpoint: Object.freeze({ space: input.space, source, entityPath, position, endpoint: input.endpoint }) });
  }
  // Search two spatial orders and walk only the narrower strip. The
  // second admitted endpoint already establishes ambiguity.
  const byX = entries.sort((a, b) => a.endpoint.position[0] - b.endpoint.position[0]);
  const byY = [...entries].sort((a, b) => a.endpoint.position[1] - b.endpoint.position[1]);
  const currentPicks = new WeakSet<CadEndpointPick>();

  return Object.freeze({
    query(view: CadRawTopView, pointerCssXY: XY, radiusCssPx = CAD_ENDPOINT_RADIUS_CSS_PX): QueryResult {
      const axes = topAxes(view);
      if (!axes || !finiteXY(pointerCssXY) || !(radiusCssPx > 0 && Number.isFinite(radiusCssPx)))
        return { kind: "invalid-view" };
      const {w,h,scale,raw:[cx,cy],css:[ax,ay]} = axes;
      const [x, y] = pointerCssXY;
      if (x < 0 || x > w || y < 0 || y > h) return { kind: "none" };

      const xPx = (row: Entry) => ax + (row.endpoint.position[0] - cx) * scale;
      // Raw Y is ascending; retain a monotonic CSS-up axis for lookup.
      const yUpPx = (row: Entry) => (h - ay) + (row.endpoint.position[1] - cy) * scale;
      const up = h - y;
      const left = Math.max(0, x-radiusCssPx), right = Math.min(w, x+radiusCssPx);
      const bottom = Math.max(0, up-radiusCssPx), top = Math.min(h, up+radiusCssPx);
      const xs = range(byX, xPx, left, right);
      const ys = range(byY, yUpPx, bottom, top);
      if (xs.first === xs.last || ys.first === ys.last) return { kind: "none" };
      const narrowerX = xs.last - xs.first <= ys.last - ys.first;
      const rows = narrowerX ? byX : byY;
      const { first, last } = narrowerX ? xs : ys;
      let selected: Entry | undefined, selectedX = 0, selectedY = 0;
      for (let i = first; i < last; i++) {
        const row = rows[i], px = xPx(row), pyUp = yUpPx(row);
        if (px < left || px > right || pyUp < bottom || pyUp > top ||
            Math.hypot(px-x,pyUp-up) > radiusCssPx) continue;
        // A nearer end must not silently disambiguate a dimension, and
        // coincident ends from distinct LINEs still have distinct receipts.
        if (selected) return { kind: "ambiguous" };
        selected = row; selectedX = px; selectedY = h - pyUp;
      }
      if (!selected) return { kind: "none" };
      const result = Object.freeze({
        kind: "unique" as const, id: selected.id, endpoint: selected.endpoint,
        markerCssXY: Object.freeze([selectedX, selectedY] as const),
      });
      currentPicks.add(result);
      return result;
    },
    pair(first: CadEndpointPick, second: CadEndpointPick): PairResult {
      if (!currentPicks.has(first) || !currentPicks.has(second)) return { ok: false, reason: "foreign-pick" };
      const a = first.endpoint, b = second.endpoint;
      if (a.entityPath.length === b.entityPath.length && a.entityPath.every((n, i) => n === b.entityPath[i]))
        return { ok: false, reason: "same-line" };
      if (a.position[0] === b.position[0] && a.position[1] === b.position[1])
        return { ok: false, reason: "same-raw-xy" };
      return { ok: true, endpoints: Object.freeze([a, b] as const) };
    },
  });
}
