import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { InteractivePreview } from "../types/blueprint";
import { cplaneZAxis, crossPt, dotPt, normalizePt } from "../viewport/cplane";
import type {
  ExactPointContextV2,
  ExactPointDefinitionV2,
  ExactPointDraftV2,
  ExactPointStepV2,
} from "./exactPointCommandV2";
import { typedExactInputPointV2 } from "./pathExactPointCommandsV2";
import type { Pt } from "./types";

const EPS = 1e-9;
const DEG_TO_RAD = Math.PI / 180;
const RAD_TO_DEG = 180 / Math.PI;

const xyz = ([x, y, z]: Pt) => ({ x, y, z });
const plus = (a: Pt, b: Pt): Pt => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const minus = (a: Pt, b: Pt): Pt => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scale = (a: Pt, value: number): Pt => [a[0] * value, a[1] * value, a[2] * value];
const between = (a: Pt, b: Pt): number => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const finite = (p: Pt): boolean => p.every(Number.isFinite);
const lineCmd = (id: string, start: Pt, end: Pt): ExactPointStepV2 => ({
  command: { type: "line", id, start: xyz(start), end: xyz(end) },
});

function parseSignedLength(raw: string, context: ExactPointContextV2): number | null {
  const cleaned = raw.trim().replace(/^length\s*=\s*/i, "");
  if (!cleaned) return null;
  const value = parseModelLength(cleaned, context.units);
  return value !== null && Number.isFinite(value) ? value : null;
}

function parseAngleDegrees(raw: string): number | null {
  const cleaned = raw
    .trim()
    .replace(/^angle\s*=\s*/i, "")
    .replace(/(?:deg(?:rees)?|°)$/i, "")
    .trim();
  if (!cleaned || !/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(cleaned)) return null;
  const value = Number(cleaned);
  return Number.isFinite(value) ? value : null;
}

function rotateAroundAxis(v: Pt, axis: Pt, radians: number): Pt {
  const k = normalizePt(axis);
  const cos = Math.cos(radians);
  const sin = Math.sin(radians);
  const kCrossV = crossPt(k, v);
  const kDotV = dotPt(k, v);
  return [
    v[0] * cos + kCrossV[0] * sin + k[0] * kDotV * (1 - cos),
    v[1] * cos + kCrossV[1] * sin + k[1] * kDotV * (1 - cos),
    v[2] * cos + kCrossV[2] * sin + k[2] * kDotV * (1 - cos),
  ];
}

function unitBisector(u1: Pt, u2: Pt, fallbackNormal: Pt): Pt {
  const sum = plus(u1, u2);
  const sumLen = Math.hypot(sum[0], sum[1], sum[2]);
  if (Number.isFinite(sumLen) && sumLen > EPS) return scale(sum, 1 / sumLen);
  const perp = crossPt(fallbackNormal, u1);
  const perpLen = Math.hypot(perp[0], perp[1], perp[2]);
  if (Number.isFinite(perpLen) && perpLen > EPS) return scale(perp, 1 / perpLen);
  const hint: Pt = Math.abs(u1[2]) < 0.9 ? [0, 0, 1] : [0, 1, 0];
  return normalizePt(crossPt(hint, u1));
}

function projectOntoAxis(point: Pt, origin: Pt, unitDir: Pt): Pt {
  const t = dotPt(minus(point, origin), unitDir);
  return plus(origin, scale(unitDir, t));
}

function computeBestFitLine(points: Pt[]): { start: Pt; end: Pt; length: number } | null {
  if (points.length < 2) return null;
  const n = points.length;
  let cx = 0;
  let cy = 0;
  let cz = 0;
  for (const p of points) {
    if (!finite(p)) return null;
    cx += p[0];
    cy += p[1];
    cz += p[2];
  }
  const centroid: Pt = [cx / n, cy / n, cz / n];

  // Symmetric 3x3 covariance matrix
  const a: number[][] = [
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
  ];
  for (const p of points) {
    const dx = p[0] - centroid[0];
    const dy = p[1] - centroid[1];
    const dz = p[2] - centroid[2];
    a[0][0] += dx * dx;
    a[0][1] += dx * dy;
    a[0][2] += dx * dz;
    a[1][1] += dy * dy;
    a[1][2] += dy * dz;
    a[2][2] += dz * dz;
  }
  a[1][0] = a[0][1];
  a[2][0] = a[0][2];
  a[2][1] = a[1][2];

  // Jacobi eigendecomposition for symmetric 3x3 matrix
  const v: number[][] = [
    [1, 0, 0],
    [0, 1, 0],
    [0, 0, 1],
  ];
  for (let iter = 0; iter < 32; iter++) {
    let p = 0;
    let q = 1;
    let maxOff = Math.abs(a[0][1]);
    if (Math.abs(a[0][2]) > maxOff) {
      p = 0;
      q = 2;
      maxOff = Math.abs(a[0][2]);
    }
    if (Math.abs(a[1][2]) > maxOff) {
      p = 1;
      q = 2;
      maxOff = Math.abs(a[1][2]);
    }
    if (maxOff <= 1e-15) break;

    const app = a[p][p];
    const aqq = a[q][q];
    const apq = a[p][q];
    const tau = (aqq - app) / (2 * apq);
    const t =
      tau >= 0
        ? 1 / (tau + Math.sqrt(1 + tau * tau))
        : -1 / (-tau + Math.sqrt(1 + tau * tau));
    const c = 1 / Math.sqrt(1 + t * t);
    const s = t * c;

    a[p][p] = app - t * apq;
    a[q][q] = aqq + t * apq;
    a[p][q] = 0;
    a[q][p] = 0;

    const r = 3 - p - q;
    const arp = a[r][p];
    const arq = a[r][q];
    a[r][p] = c * arp - s * arq;
    a[p][r] = a[r][p];
    a[r][q] = s * arp + c * arq;
    a[q][r] = a[r][q];

    for (let i = 0; i < 3; i++) {
      const vip = v[i][p];
      const viq = v[i][q];
      v[i][p] = c * vip - s * viq;
      v[i][q] = s * vip + c * viq;
    }
  }

  // Pick eigenvector corresponding to the largest eigenvalue
  let bestIdx = 0;
  if (a[1][1] > a[bestIdx][bestIdx]) bestIdx = 1;
  if (a[2][2] > a[bestIdx][bestIdx]) bestIdx = 2;
  const dir = normalizePt([v[0][bestIdx], v[1][bestIdx], v[2][bestIdx]]);

  let tMin = Infinity;
  let tMax = -Infinity;
  for (const p of points) {
    const t = dotPt(minus(p, centroid), dir);
    if (t < tMin) tMin = t;
    if (t > tMax) tMax = t;
  }
  const length = tMax - tMin;
  if (!Number.isFinite(length) || length <= EPS) return null;
  const start = plus(centroid, scale(dir, tMin));
  const end = plus(centroid, scale(dir, tMax));
  if (!finite(start) || !finite(end)) return null;
  return { start, end, length };
}

function makeLineBothSides(): ExactPointDefinitionV2 {
  const name = "LineBothSides";
  return {
    start(_raw, context) {
      const make = (mid?: Pt): ExactPointDraftV2 => {
        if (!mid) {
          return {
            prompt: `${name}: Midpoint of line`,
            points: [],
            step(input) {
              if (input.kind === "point") {
                if (!finite(input.point)) return { error: `${name}: pick a finite midpoint.` };
                return make([...input.point]);
              }
              if (input.kind === "finish") return { error: `${name}: pick a midpoint first.` };
              const pt = typedExactInputPointV2(input.text, context);
              return pt ? make(pt) : { error: `${name}: enter midpoint coordinates.` };
            },
          };
        }

        const commitEnd = (end: Pt): ExactPointStepV2 => {
          const half = between(mid, end);
          if (!finite(end) || !Number.isFinite(half) || half <= EPS) {
            return { error: `${name}: pick an end point distinct from the midpoint.` };
          }
          const start = minus(scale(mid, 2), end);
          return lineCmd(context.id, start, end);
        };

        return {
          prompt: `${name}: End point or half-length`,
          points: [mid],
          options: { Undo: "" },
          step(input) {
            if (input.kind === "point") return commitEnd(input.point);
            if (input.kind === "finish") return { error: `${name}: pick an end point or type a half-length.` };
            const text = input.text.trim().replace(/^_/, "");
            if (/^(u|undo)$/i.test(text)) return make(undefined);
            const pt = typedExactInputPointV2(text, context, mid);
            if (pt) return commitEnd(pt);
            const halfLen = parseSignedLength(text, context);
            if (halfLen !== null && Math.abs(halfLen) > EPS) {
              const dirRaw = input.cursor ? minus(input.cursor, mid) : context.plane.xAxis;
              const span = Math.hypot(dirRaw[0], dirRaw[1], dirRaw[2]);
              if (!Number.isFinite(span) || span <= EPS) {
                return { error: `${name}: aim the cursor to specify a direction for the half-length.` };
              }
              const end = plus(mid, scale(dirRaw, halfLen / span));
              return commitEnd(end);
            }
            return { error: `${name}: enter end coordinates or a non-zero half-length.` };
          },
          preview(point): InteractivePreview | null {
            if (!finite(point)) return null;
            const half = between(mid, point);
            if (!Number.isFinite(half) || half <= EPS) {
              return { meshes: [], curves: [], markers: [[...mid]], guideLines: [] };
            }
            const start = minus(scale(mid, 2), point);
            return {
              meshes: [],
              curves: [],
              markers: [[...mid]],
              guideLines: [{ from: start, to: point, dashed: true }],
              dimensionLabel: formatMeasurement(half * 2, 1, context.units),
              dimensionAnchor: point,
            };
          },
        };
      };
      return make();
    },
  };
}

function makeLineVertical(): ExactPointDefinitionV2 {
  const name = "LineVertical";
  return {
    start(_raw, context) {
      const normal = cplaneZAxis(context.plane);
      const make = (base?: Pt): ExactPointDraftV2 => {
        if (!base) {
          return {
            prompt: `${name}: Start of line`,
            points: [],
            planePolicy: "free",
            step(input) {
              if (input.kind === "point") {
                if (!finite(input.point)) return { error: `${name}: pick a finite base point.` };
                return make([...input.point]);
              }
              if (input.kind === "finish") return { error: `${name}: pick a base point first.` };
              const pt = typedExactInputPointV2(input.text, context);
              return pt ? make(pt) : { error: `${name}: enter base point coordinates.` };
            },
          };
        }

        const commitHeight = (height: number): ExactPointStepV2 => {
          if (!Number.isFinite(height) || Math.abs(height) <= EPS) {
            return { error: `${name}: enter or pick a non-zero vertical length.` };
          }
          const end = plus(base, scale(normal, height));
          return finite(end)
            ? lineCmd(context.id, base, end)
            : { error: `${name}: resulting end point is not finite.` };
        };

        return {
          prompt: `${name}: Height or end point along CPlane Z`,
          points: [base],
          planePolicy: "free",
          options: { Undo: "" },
          step(input) {
            if (input.kind === "point") {
              if (!finite(input.point)) return { error: `${name}: pick a finite point.` };
              return commitHeight(dotPt(minus(input.point, base), normal));
            }
            if (input.kind === "finish") return { error: `${name}: pick a height or type a signed length.` };
            const text = input.text.trim().replace(/^_/, "");
            if (/^(u|undo)$/i.test(text)) return make(undefined);
            const pt = typedExactInputPointV2(text, context, base);
            if (pt) return commitHeight(dotPt(minus(pt, base), normal));
            const length = parseSignedLength(text, context);
            if (length !== null) return commitHeight(length);
            return { error: `${name}: enter a signed vertical length or coordinates.` };
          },
          preview(point): InteractivePreview | null {
            if (!finite(point)) return null;
            const height = dotPt(minus(point, base), normal);
            if (!Number.isFinite(height) || Math.abs(height) <= EPS) {
              return { meshes: [], curves: [], markers: [[...base]], guideLines: [] };
            }
            const end = plus(base, scale(normal, height));
            return {
              meshes: [],
              curves: [],
              markers: [[...base]],
              guideLines: [{ from: base, to: end, dashed: true }],
              dimensionLabel: formatMeasurement(Math.abs(height), 1, context.units),
              dimensionAnchor: end,
            };
          },
        };
      };
      return make();
    },
  };
}

function makeLineAngled(): ExactPointDefinitionV2 {
  const name = "LineAngled";
  const DEFAULT_ANGLE_DEG = 45;
  return {
    start(_raw, context) {
      const normal = cplaneZAxis(context.plane);
      const make = (
        start?: Pt,
        baseDirPt?: Pt,
        angleDeg?: number,
      ): ExactPointDraftV2 => {
        if (!start) {
          return {
            prompt: `${name}: Start of base line`,
            points: [],
            step(input) {
              if (input.kind === "point") {
                if (!finite(input.point)) return { error: `${name}: pick a finite start point.` };
                return make([...input.point]);
              }
              if (input.kind === "finish") return { error: `${name}: pick a start point first.` };
              const pt = typedExactInputPointV2(input.text, context);
              return pt ? make(pt) : { error: `${name}: enter start point coordinates.` };
            },
          };
        }

        if (!baseDirPt) {
          const acceptBase = (pt: Pt): ExactPointStepV2 => {
            const len = between(start, pt);
            if (!finite(pt) || !Number.isFinite(len) || len <= EPS) {
              return { error: `${name}: pick a base direction point distinct from the start.` };
            }
            return make(start, [...pt]);
          };
          return {
            prompt: `${name}: Base line direction point`,
            points: [start],
            options: { Undo: "" },
            step(input) {
              if (input.kind === "point") return acceptBase(input.point);
              if (input.kind === "finish") return { error: `${name}: pick a base direction point.` };
              const text = input.text.trim().replace(/^_/, "");
              if (/^(u|undo)$/i.test(text)) return make();
              const pt = typedExactInputPointV2(text, context, start);
              return pt ? acceptBase(pt) : { error: `${name}: enter base direction coordinates.` };
            },
            preview(point): InteractivePreview | null {
              if (!finite(point)) return null;
              const len = between(start, point);
              if (!Number.isFinite(len) || len <= EPS) {
                return { meshes: [], curves: [], markers: [[...start]], guideLines: [] };
              }
              return {
                meshes: [],
                curves: [],
                markers: [[...start]],
                guideLines: [{ from: start, to: point, dashed: true }],
                dimensionLabel: formatMeasurement(len, 1, context.units),
                dimensionAnchor: point,
              };
            },
          };
        }

        const baseLen = between(start, baseDirPt);
        const baseUnit = normalizePt(minus(baseDirPt, start));

        if (angleDeg === undefined) {
          const angleFromPoint = (refPt: Pt): number | null => {
            const v = minus(refPt, start);
            const len = Math.hypot(v[0], v[1], v[2]);
            if (!Number.isFinite(len) || len <= EPS) return null;
            const sinPart = dotPt(crossPt(baseUnit, v), normal);
            const cosPart = dotPt(baseUnit, v);
            if (Math.hypot(sinPart, cosPart) <= EPS) return null;
            return Math.atan2(sinPart, cosPart) * RAD_TO_DEG;
          };

          return {
            prompt: `${name}: Angle in degrees (Enter=${DEFAULT_ANGLE_DEG}°) or angle reference point`,
            points: [start, baseDirPt],
            canFinish: true,
            options: { Angle: `${DEFAULT_ANGLE_DEG}`, Undo: "" },
            step(input) {
              if (input.kind === "finish") return make(start, baseDirPt, DEFAULT_ANGLE_DEG);
              if (input.kind === "point") {
                if (!finite(input.point)) return { error: `${name}: pick a finite reference point.` };
                const deg = angleFromPoint(input.point);
                if (deg === null) return { error: `${name}: pick an angle reference point distinct from the start.` };
                return make(start, baseDirPt, deg);
              }
              const text = input.text.trim().replace(/^_/, "");
              if (/^(u|undo)$/i.test(text)) return make(start);
              const parsedAngle = parseAngleDegrees(text);
              if (parsedAngle !== null) return make(start, baseDirPt, parsedAngle);
              const pt = typedExactInputPointV2(text, context, start);
              if (pt) {
                const deg = angleFromPoint(pt);
                if (deg === null) return { error: `${name}: pick an angle reference point distinct from the start.` };
                return make(start, baseDirPt, deg);
              }
              return { error: `${name}: enter an angle in degrees or pick a reference point.` };
            },
            preview(point): InteractivePreview | null {
              if (!finite(point)) return null;
              const deg = angleFromPoint(point);
              const guides: InteractivePreview["guideLines"] = [
                { from: start, to: baseDirPt, dashed: false },
              ];
              if (deg === null) {
                return { meshes: [], curves: [], markers: [[...start], [...baseDirPt]], guideLines: guides };
              }
              const rayDir = normalizePt(rotateAroundAxis(baseUnit, normal, deg * DEG_TO_RAD));
              const previewEnd = plus(start, scale(rayDir, baseLen));
              guides.push({ from: start, to: previewEnd, dashed: true });
              return {
                meshes: [],
                curves: [],
                markers: [[...start], [...baseDirPt]],
                guideLines: guides,
                dimensionLabel: `${deg.toFixed(1)}°`,
                dimensionAnchor: previewEnd,
              };
            },
          };
        }

        const angledUnit = normalizePt(rotateAroundAxis(baseUnit, normal, angleDeg * DEG_TO_RAD));
        const commitLength = (len: number): ExactPointStepV2 => {
          if (!Number.isFinite(len) || Math.abs(len) <= EPS) {
            return { error: `${name}: enter or pick a non-zero length.` };
          }
          const end = plus(start, scale(angledUnit, len));
          return finite(end)
            ? lineCmd(context.id, start, end)
            : { error: `${name}: resulting end point is not finite.` };
        };

        return {
          prompt: `${name}: Length along ${angleDeg.toFixed(1)}° line`,
          points: [start, baseDirPt],
          options: { Angle: `${Number(angleDeg.toFixed(4))}`, Undo: "" },
          step(input) {
            if (input.kind === "point") {
              if (!finite(input.point)) return { error: `${name}: pick a finite end point.` };
              return commitLength(dotPt(minus(input.point, start), angledUnit));
            }
            if (input.kind === "finish") return { error: `${name}: pick or type a length.` };
            const text = input.text.trim().replace(/^_/, "");
            if (/^(u|undo)$/i.test(text)) return make(start, baseDirPt);
            const pt = typedExactInputPointV2(text, context, start);
            if (pt) return commitLength(dotPt(minus(pt, start), angledUnit));
            const len = parseSignedLength(text, context);
            if (len !== null) return commitLength(len);
            return { error: `${name}: enter a length or pick a point along the angled line.` };
          },
          preview(point): InteractivePreview | null {
            if (!finite(point)) return null;
            const len = dotPt(minus(point, start), angledUnit);
            const guides: InteractivePreview["guideLines"] = [
              { from: start, to: baseDirPt, dashed: false },
            ];
            if (!Number.isFinite(len) || Math.abs(len) <= EPS) {
              return { meshes: [], curves: [], markers: [[...start], [...baseDirPt]], guideLines: guides };
            }
            const end = plus(start, scale(angledUnit, len));
            guides.push({ from: start, to: end, dashed: true });
            return {
              meshes: [],
              curves: [],
              markers: [[...start], [...baseDirPt]],
              guideLines: guides,
              dimensionLabel: formatMeasurement(Math.abs(len), 1, context.units),
              dimensionAnchor: end,
            };
          },
        };
      };
      return make();
    },
  };
}

function makeLineBisector(): ExactPointDefinitionV2 {
  const name = "LineBisector";
  return {
    start(_raw, context) {
      const normal = cplaneZAxis(context.plane);
      const make = (vertex?: Pt, ray1Pt?: Pt, ray2Pt?: Pt): ExactPointDraftV2 => {
        if (!vertex) {
          return {
            prompt: `${name}: Start of bisector line (vertex)`,
            points: [],
            step(input) {
              if (input.kind === "point") {
                if (!finite(input.point)) return { error: `${name}: pick a finite vertex.` };
                return make([...input.point]);
              }
              if (input.kind === "finish") return { error: `${name}: pick a vertex first.` };
              const pt = typedExactInputPointV2(input.text, context);
              return pt ? make(pt) : { error: `${name}: enter vertex coordinates.` };
            },
          };
        }

        if (!ray1Pt) {
          const acceptRay1 = (pt: Pt): ExactPointStepV2 => {
            if (!finite(pt) || between(vertex, pt) <= EPS) {
              return { error: `${name}: pick a first ray point distinct from the vertex.` };
            }
            return make(vertex, [...pt]);
          };
          return {
            prompt: `${name}: First angle ray point`,
            points: [vertex],
            options: { Undo: "" },
            step(input) {
              if (input.kind === "point") return acceptRay1(input.point);
              if (input.kind === "finish") return { error: `${name}: pick the first ray point.` };
              const text = input.text.trim().replace(/^_/, "");
              if (/^(u|undo)$/i.test(text)) return make();
              const pt = typedExactInputPointV2(text, context, vertex);
              return pt ? acceptRay1(pt) : { error: `${name}: enter first ray coordinates.` };
            },
            preview(point): InteractivePreview | null {
              if (!finite(point) || between(vertex, point) <= EPS) {
                return { meshes: [], curves: [], markers: [[...vertex]], guideLines: [] };
              }
              return {
                meshes: [],
                curves: [],
                markers: [[...vertex]],
                guideLines: [{ from: vertex, to: point, dashed: true }],
              };
            },
          };
        }

        const u1 = normalizePt(minus(ray1Pt, vertex));
        const ray1Len = between(vertex, ray1Pt);

        if (!ray2Pt) {
          const acceptRay2 = (pt: Pt): ExactPointStepV2 => {
            if (!finite(pt) || between(vertex, pt) <= EPS) {
              return { error: `${name}: pick a second ray point distinct from the vertex.` };
            }
            return make(vertex, ray1Pt, [...pt]);
          };
          return {
            prompt: `${name}: Second angle ray point`,
            points: [vertex, ray1Pt],
            options: { Undo: "" },
            step(input) {
              if (input.kind === "point") return acceptRay2(input.point);
              if (input.kind === "finish") return { error: `${name}: pick the second ray point.` };
              const text = input.text.trim().replace(/^_/, "");
              if (/^(u|undo)$/i.test(text)) return make(vertex);
              const pt = typedExactInputPointV2(text, context, vertex);
              return pt ? acceptRay2(pt) : { error: `${name}: enter second ray coordinates.` };
            },
            preview(point): InteractivePreview | null {
              if (!finite(point) || between(vertex, point) <= EPS) {
                return {
                  meshes: [],
                  curves: [],
                  markers: [[...vertex], [...ray1Pt]],
                  guideLines: [{ from: vertex, to: ray1Pt, dashed: false }],
                };
              }
              const u2 = normalizePt(minus(point, vertex));
              const bisector = unitBisector(u1, u2, normal);
              const previewEnd = plus(vertex, scale(bisector, ray1Len));
              return {
                meshes: [],
                curves: [],
                markers: [[...vertex], [...ray1Pt]],
                guideLines: [
                  { from: vertex, to: ray1Pt, dashed: false },
                  { from: vertex, to: point, dashed: false },
                  { from: vertex, to: previewEnd, dashed: true },
                ],
              };
            },
          };
        }

        const u2 = normalizePt(minus(ray2Pt, vertex));
        const bisector = unitBisector(u1, u2, normal);
        const commitLength = (len: number): ExactPointStepV2 => {
          if (!Number.isFinite(len) || Math.abs(len) <= EPS) {
            return { error: `${name}: enter or pick a non-zero length along the bisector.` };
          }
          const end = plus(vertex, scale(bisector, len));
          return finite(end)
            ? lineCmd(context.id, vertex, end)
            : { error: `${name}: resulting end point is not finite.` };
        };

        return {
          prompt: `${name}: Length along angle bisector`,
          points: [vertex, ray1Pt, ray2Pt],
          options: { Undo: "" },
          step(input) {
            if (input.kind === "point") {
              if (!finite(input.point)) return { error: `${name}: pick a finite end point.` };
              return commitLength(dotPt(minus(input.point, vertex), bisector));
            }
            if (input.kind === "finish") return { error: `${name}: pick or type a length.` };
            const text = input.text.trim().replace(/^_/, "");
            if (/^(u|undo)$/i.test(text)) return make(vertex, ray1Pt);
            const pt = typedExactInputPointV2(text, context, vertex);
            if (pt) return commitLength(dotPt(minus(pt, vertex), bisector));
            const len = parseSignedLength(text, context);
            if (len !== null) return commitLength(len);
            return { error: `${name}: enter a length or pick a point along the bisector.` };
          },
          preview(point): InteractivePreview | null {
            if (!finite(point)) return null;
            const len = dotPt(minus(point, vertex), bisector);
            const guides: InteractivePreview["guideLines"] = [
              { from: vertex, to: ray1Pt, dashed: false },
              { from: vertex, to: ray2Pt, dashed: false },
            ];
            if (!Number.isFinite(len) || Math.abs(len) <= EPS) {
              return {
                meshes: [],
                curves: [],
                markers: [[...vertex], [...ray1Pt], [...ray2Pt]],
                guideLines: guides,
              };
            }
            const end = plus(vertex, scale(bisector, len));
            guides.push({ from: vertex, to: end, dashed: true });
            return {
              meshes: [],
              curves: [],
              markers: [[...vertex], [...ray1Pt], [...ray2Pt]],
              guideLines: guides,
              dimensionLabel: formatMeasurement(Math.abs(len), 1, context.units),
              dimensionAnchor: end,
            };
          },
        };
      };
      return make();
    },
  };
}

function makeLineFourPoint(): ExactPointDefinitionV2 {
  const name = "LineFourPoint";
  return {
    start(_raw, context) {
      const make = (points: Pt[]): ExactPointDraftV2 => {
        const count = points.length;
        const prompts = [
          `${name}: First axis point`,
          `${name}: Second axis point`,
          `${name}: Third point (projected start)`,
          `${name}: Fourth point (projected end)`,
        ];

        const addPoint = (pt: Pt): ExactPointStepV2 => {
          if (!finite(pt)) return { error: `${name}: pick a finite point.` };
          if (count === 1 && between(points[0], pt) <= EPS) {
            return { error: `${name}: second axis point must differ from the first.` };
          }
          if (count === 3) {
            const axis = normalizePt(minus(points[1], points[0]));
            const start = projectOntoAxis(points[2], points[0], axis);
            const end = projectOntoAxis(pt, points[0], axis);
            const span = between(start, end);
            if (!Number.isFinite(span) || span <= EPS) {
              return { error: `${name}: projected start and end points coincide.` };
            }
            return lineCmd(context.id, start, end);
          }
          return make([...points, [...pt]]);
        };

        return {
          prompt: prompts[count] ?? `${name}: Pick point`,
          points,
          planePolicy: "free",
          options: count > 0 ? { Undo: "" } : undefined,
          step(input) {
            if (input.kind === "point") return addPoint(input.point);
            if (input.kind === "finish") return { error: `${name}: pick all four points.` };
            const text = input.text.trim().replace(/^_/, "");
            if (/^(u|undo)$/i.test(text)) {
              return count > 0 ? make(points.slice(0, -1)) : { error: `${name}: no point to undo.` };
            }
            const pt = typedExactInputPointV2(text, context, points[count - 1]);
            return pt ? addPoint(pt) : { error: `${name}: enter point coordinates.` };
          },
          preview(point): InteractivePreview | null {
            if (!finite(point) || count === 0) return null;
            if (count === 1) {
              const len = between(points[0], point);
              if (!Number.isFinite(len) || len <= EPS) {
                return { meshes: [], curves: [], markers: [[...points[0]]], guideLines: [] };
              }
              return {
                meshes: [],
                curves: [],
                markers: [[...points[0]]],
                guideLines: [{ from: points[0], to: point, dashed: true }],
                dimensionLabel: formatMeasurement(len, 1, context.units),
                dimensionAnchor: point,
              };
            }
            const axis = normalizePt(minus(points[1], points[0]));
            if (count === 2) {
              const projected = projectOntoAxis(point, points[0], axis);
              return {
                meshes: [],
                curves: [],
                markers: [[...points[0]], [...points[1]], projected],
                guideLines: [
                  { from: points[0], to: points[1], dashed: false },
                  { from: point, to: projected, dashed: true },
                ],
              };
            }
            const start = projectOntoAxis(points[2], points[0], axis);
            const end = projectOntoAxis(point, points[0], axis);
            const span = between(start, end);
            const guides: InteractivePreview["guideLines"] = [
              { from: points[0], to: points[1], dashed: false },
              { from: points[2], to: start, dashed: true },
              { from: point, to: end, dashed: true },
            ];
            if (Number.isFinite(span) && span > EPS) {
              guides.push({ from: start, to: end, dashed: true });
            }
            return {
              meshes: [],
              curves: [],
              markers: [[...points[0]], [...points[1]], [...points[2]], start, end],
              guideLines: guides,
              ...(Number.isFinite(span) && span > EPS
                ? {
                    dimensionLabel: formatMeasurement(span, 1, context.units),
                    dimensionAnchor: end,
                  }
                : {}),
            };
          },
        };
      };
      return make([]);
    },
  };
}

function makeLineThroughPt(): ExactPointDefinitionV2 {
  const name = "LineThroughPt";
  return {
    start(_raw, context) {
      const make = (points: Pt[]): ExactPointDraftV2 => {
        const canFinish = points.length >= 2;
        const finish = (): ExactPointStepV2 => {
          if (points.length < 2) return { error: `${name}: pick at least 2 points.` };
          const fit = computeBestFitLine(points);
          if (!fit) return { error: `${name}: points must not all coincide.` };
          return lineCmd(context.id, fit.start, fit.end);
        };
        const addPoint = (pt: Pt): ExactPointStepV2 => {
          if (!finite(pt)) return { error: `${name}: pick a finite point.` };
          return make([...points, [...pt]]);
        };

        return {
          prompt: `${name}: ${points.length ? "Next point" : "First point"}${
            canFinish ? " · Enter finishes · Undo removes the last point" : ""
          }`,
          points,
          planePolicy: "free",
          canFinish,
          options: points.length ? { Undo: "" } : undefined,
          step(input) {
            if (input.kind === "point") return addPoint(input.point);
            if (input.kind === "finish") return finish();
            const text = input.text.trim().replace(/^_/, "");
            if (/^(u|undo)$/i.test(text)) {
              return points.length
                ? make(points.slice(0, -1))
                : { error: `${name}: no point to undo.` };
            }
            const pt = typedExactInputPointV2(text, context, points[points.length - 1]);
            return pt ? addPoint(pt) : { error: `${name}: enter 3D point coordinates.` };
          },
          preview(point): InteractivePreview | null {
            if (!finite(point) || !points.length) return null;
            const fit = computeBestFitLine([...points, point]);
            if (!fit) {
              return {
                meshes: [],
                curves: [],
                markers: points.map((q) => [...q]),
                guideLines: [],
              };
            }
            return {
              meshes: [],
              curves: [],
              markers: points.map((q) => [...q]),
              guideLines: [{ from: fit.start, to: fit.end, dashed: true }],
              dimensionLabel: formatMeasurement(fit.length, 1, context.units),
              dimensionAnchor: fit.end,
            };
          },
        };
      };
      return make([]);
    },
  };
}

export const lineVariantExactPointCommandsV2: Readonly<
  Record<string, ExactPointDefinitionV2>
> = {
  LineBothSides: makeLineBothSides(),
  LineVertical: makeLineVertical(),
  LineAngled: makeLineAngled(),
  LineBisector: makeLineBisector(),
  LineFourPoint: makeLineFourPoint(),
  LineThroughPt: makeLineThroughPt(),
};
