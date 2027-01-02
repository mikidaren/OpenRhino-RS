// Analytic wireframe previews only; exact geometry is constructed by pure-Rust KernelCommandV2.
import { formatMeasurement, parseModelLength, type MeasurementUnit } from "../core/measurement";
import {
  cplanePointToWorld,
  cplaneZAxis,
  dotPt,
  type CPlanePt as Pt,
  type CPlaneState,
} from "../viewport/cplane";
import type { InteractivePreview } from "../types/blueprint";
import type { ExactPointContextV2, ExactPointDefinitionV2, ExactPointDraftV2, ExactPointInputV2 } from "./exactPointCommandV2";
import { startRoundSolidV2 } from "./roundExactPointCommandsV2";

type XYZ = Readonly<{ x: number; y: number; z: number }>;
const sub = (a: Pt, b: Pt): Pt => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const plus = (a: Pt, b: Pt, k = 1): Pt => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const finite = (p: Pt) => p.every(Number.isFinite);
const xyz = ([x, y, z]: Pt): XYZ => ({ x: x === 0 ? 0 : x, y: y === 0 ? 0 : y, z: z === 0 ? 0 : z });
const frameOf = (origin: Pt, plane: CPlaneState) => {
  const n = cplaneZAxis(plane);
  return {
    origin: xyz(origin),
    x_axis: xyz(plane.xAxis),
    y_axis: xyz(plane.yAxis),
    normal: xyz(n),
  };
};

function ringEdges(
  guideLines: InteractivePreview["guideLines"],
  center: Pt,
  xAxis: Pt,
  yAxis: Pt,
  rx: number,
  ry = rx,
  segments = 28,
) {
  const pt = (i: number) => {
    const a = (i / segments) * Math.PI * 2;
    return plus(plus(center, xAxis, rx * Math.cos(a)), yAxis, ry * Math.sin(a));
  };
  let prev = pt(0);
  for (let i = 1; i <= segments; i++) {
    const next = pt(i);
    guideLines.push({ from: prev, to: next });
    prev = next;
  }
}

function polygonEdges(
  guideLines: InteractivePreview["guideLines"],
  center: Pt,
  xAxis: Pt,
  yAxis: Pt,
  radius: number,
  sides: number,
) {
  const pts: Pt[] = [];
  for (let i = 0; i < sides; i++) {
    const a = (i / sides) * Math.PI * 2;
    pts.push(plus(plus(center, xAxis, radius * Math.cos(a)), yAxis, radius * Math.sin(a)));
  }
  for (let i = 0; i < sides; i++) {
    guideLines.push({ from: pts[i]!, to: pts[(i + 1) % sides]! });
  }
  return pts;
}

function parseLen(raw: string, units: MeasurementUnit): number | undefined {
  const v = parseModelLength(raw.trim(), units);
  return v !== null && Number.isFinite(v) && v > 0 ? v : undefined;
}

function parseTextPoint(s: string, plane: CPlaneState, units: MeasurementUnit, prev?: Pt): Pt | undefined {
  const n = cplaneZAxis(plane);
  const t = s.trim();
  const prefix = /^[wr]/i.exec(t)?.[0].toLowerCase();
  const parts = t.slice(prefix ? 1 : 0).split(",").map((x) => parseModelLength(x.trim(), units));
  if (parts.length !== 2 && parts.length !== 3) return undefined;
  if (parts.some((v) => v === null || !Number.isFinite(v))) return undefined;
  const [x, y, z] = parts as [number, number, number];
  if (prefix === "w") return parts.length === 3 ? [x, y, z] : undefined;
  const base = prefix === "r" ? (prev ?? plane.origin) : plane.origin;
  return plus(cplanePointToWorld({ ...plane, origin: base }, x, y), n, z ?? 0);
}

function radialDist(p: Pt, c: Pt, plane: CPlaneState): number {
  const d = sub(p, c);
  return Math.hypot(dotPt(d, plane.xAxis), dotPt(d, plane.yAxis));
}

function startTorusV2(_raw: string, ctx: ExactPointContextV2): ExactPointDraftV2 {
  const { plane, units, id } = ctx;
  const n = cplaneZAxis(plane);
  const make = (points: Pt[], major?: number): ExactPointDraftV2 => {
    const [center] = points;
    const prompt = !center
      ? "Center of torus:"
      : major === undefined
        ? "Major radius (or press Enter for 2m):"
        : "Minor (tube) radius (or press Enter for 0.5m):";
    return {
      prompt,
      points,
      options: {},
      planePolicy: "plane",
      pickConstraint: { kind: "cplane" },
      preview(p: Pt): InteractivePreview | null {
        if (!center || !finite(p)) return null;
        const r = Math.max(1e-3, radialDist(p, center, plane));
        const guideLines: InteractivePreview["guideLines"] = [];
        if (major === undefined) {
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        const minor = Math.min(major * 0.9, Math.max(1e-3, Math.hypot(...sub(p, plus(center, plane.xAxis, major)))));
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, major);
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, major + minor);
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, Math.max(1e-3, major - minor));
        ringEdges(guideLines, plus(center, plane.xAxis, major), plane.xAxis, n, minor, minor, 20);
        return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R ${formatMeasurement(major, 1, units)} / r ${formatMeasurement(minor, 1, units)}`, dimensionAnchor: p };
      },
      step(input: ExactPointInputV2) {
        if (!center) {
          const p = input.kind === "point" ? input.point : input.kind === "text" ? parseTextPoint(input.text, plane, units) : undefined;
          return p && finite(p) ? make([[...p]]) : { error: prompt };
        }
        if (major === undefined) {
          let r = 2;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const parsed = parseLen(input.text, units);
            if (!parsed) return { error: "Torus: enter a positive major radius." };
            r = parsed;
          }
          if (!(r > 1e-4)) return { error: "Torus: major radius must be positive." };
          return make(points, r);
        }
        let minor = Math.min(0.5, major * 0.45);
        if (input.kind === "point") minor = Math.hypot(...sub(input.point, plus(center, plane.xAxis, major)));
        else if (input.kind === "text" && input.text.trim()) {
          const parsed = parseLen(input.text, units);
          if (!parsed) return { error: "Torus: enter a positive minor radius." };
          minor = parsed;
        }
        // Smooth clamp so horn/spindle self-intersection never surprises the user.
        const clamped = Math.min(major * 0.95, Math.max(1e-4, minor));
        return {
          command: {
            type: "torus",
            id,
            placement: frameOf(center, plane),
            major_radius: major,
            minor_radius: clamped,
          },
        };
      },
    };
  };
  return make([]);
}

function startTubeV2(_raw: string, ctx: ExactPointContextV2): ExactPointDraftV2 {
  const { plane, units, id } = ctx;
  const n = cplaneZAxis(plane);
  // Preserve legal wall dimensions; keep the legacy grip behavior outside the tube.
  const innerRadiusAt = (r: number, outer: number) =>
    r > 0 && r < outer ? r : Math.min(outer * 0.95, Math.max(1e-4, r));
  const make = (center?: Pt, outer?: number, inner?: number): ExactPointDraftV2 => {
    const prompt = !center
      ? "Base center of tube:"
      : outer === undefined
        ? "Outer radius (or press Enter for 2m):"
        : inner === undefined
          ? "Inner radius (or press Enter for 1m):"
          : "Height (or press Enter for 3m):";
    return {
      prompt,
      points: center ? [center] : [],
      options: {},
      planePolicy: "plane",
      pickConstraint: center && inner !== undefined ? { kind: "surface-distance", basePoint: center, axis: n } : { kind: "cplane" },
      preview(p: Pt): InteractivePreview | null {
        if (!center || !finite(p)) return null;
        const guideLines: InteractivePreview["guideLines"] = [];
        if (outer === undefined) {
          const r = Math.max(1e-3, radialDist(p, center, plane));
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R_out ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        if (inner === undefined) {
          const r = innerRadiusAt(radialDist(p, center, plane), outer);
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, outer);
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R_in ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        const h = Math.max(1e-3, Math.abs(dotPt(sub(p, center), n)));
        const top = plus(center, n, h);
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, outer);
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, inner);
        ringEdges(guideLines, top, plane.xAxis, plane.yAxis, outer);
        ringEdges(guideLines, top, plane.xAxis, plane.yAxis, inner);
        return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `H ${formatMeasurement(h, 1, units)}`, dimensionAnchor: p };
      },
      step(input: ExactPointInputV2) {
        if (!center) {
          const p = input.kind === "point" ? input.point : input.kind === "text" ? parseTextPoint(input.text, plane, units) : undefined;
          return p && finite(p) ? make([...p]) : { error: prompt };
        }
        if (outer === undefined) {
          let r = 2;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: "Tube: enter a positive outer radius." };
            r = v;
          }
          if (!(r > 1e-4)) return { error: "Tube: outer radius must be positive." };
          return make(center, r);
        }
        if (inner === undefined) {
          let r = outer * 0.5;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: "Tube: enter a positive inner radius." };
            r = v;
          }
          return make(center, outer, innerRadiusAt(r, outer));
        }
        let h = 3;
        if (input.kind === "point") h = Math.abs(dotPt(sub(input.point, center), n));
        else if (input.kind === "text" && input.text.trim()) {
          const v = parseLen(input.text, units);
          if (!v) return { error: "Tube: enter a positive height." };
          h = v;
        }
        if (!(h > 1e-4)) return { error: "Tube: height must be positive." };
        return {
          command: {
            type: "tube",
            id,
            placement: frameOf(center, plane),
            outer_radius: outer,
            inner_radius: inner,
            height: h,
          },
        };
      },
    };
  };
  return make();
}

function startTConeV2(_raw: string, ctx: ExactPointContextV2): ExactPointDraftV2 {
  const { plane, units, id } = ctx;
  const n = cplaneZAxis(plane);
  const make = (center?: Pt, bottomR?: number, topR?: number): ExactPointDraftV2 => {
    const prompt = !center
      ? "Base center of truncated cone:"
      : bottomR === undefined
        ? "Base radius (or press Enter for 2m):"
        : topR === undefined
          ? "Top radius (or press Enter for 1m):"
          : "Height (or press Enter for 3m):";
    return {
      prompt,
      points: center ? [center] : [],
      options: {},
      planePolicy: "plane",
      pickConstraint: center && topR !== undefined ? { kind: "surface-distance", basePoint: center, axis: n } : { kind: "cplane" },
      preview(p: Pt): InteractivePreview | null {
        if (!center || !finite(p)) return null;
        const guideLines: InteractivePreview["guideLines"] = [];
        if (bottomR === undefined) {
          const r = Math.max(1e-3, radialDist(p, center, plane));
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R_bot ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        if (topR === undefined) {
          const r = Math.max(0.01, radialDist(p, center, plane));
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, bottomR);
          ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R_top ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        const h = Math.max(1e-3, Math.abs(dotPt(sub(p, center), n)));
        const top = plus(center, n, h);
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, bottomR);
        ringEdges(guideLines, top, plane.xAxis, plane.yAxis, topR);
        for (const [u, v] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
          guideLines.push({
            from: plus(plus(center, plane.xAxis, bottomR * u), plane.yAxis, bottomR * v),
            to: plus(plus(top, plane.xAxis, topR * u), plane.yAxis, topR * v),
          });
        }
        return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `H ${formatMeasurement(h, 1, units)}`, dimensionAnchor: p };
      },
      step(input: ExactPointInputV2) {
        if (!center) {
          const p = input.kind === "point" ? input.point : input.kind === "text" ? parseTextPoint(input.text, plane, units) : undefined;
          return p && finite(p) ? make([...p]) : { error: prompt };
        }
        if (bottomR === undefined) {
          let r = 2;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: "TCone: enter a positive base radius." };
            r = v;
          }
          if (!(r > 1e-4)) return { error: "TCone: base radius must be positive." };
          return make(center, r);
        }
        if (topR === undefined) {
          let r = bottomR * 0.5;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseModelLength(input.text.trim(), units);
            if (v === null || !Number.isFinite(v) || v < 0) return { error: "TCone: enter a non-negative top radius." };
            r = v;
          }
          return make(center, bottomR, r);
        }
        let h = 3;
        if (input.kind === "point") h = Math.abs(dotPt(sub(input.point, center), n));
        else if (input.kind === "text" && input.text.trim()) {
          const v = parseLen(input.text, units);
          if (!v) return { error: "TCone: enter a positive height." };
          h = v;
        }
        if (!(h > 1e-4)) return { error: "TCone: height must be positive." };
        return {
          command: {
            type: "truncated_cone",
            id,
            placement: frameOf(center, plane),
            bottom_radius: bottomR,
            top_radius: topR,
            height: h,
          },
        };
      },
    };
  };
  return make();
}

function startPyramidV2(truncated: boolean, _raw: string, ctx: ExactPointContextV2): ExactPointDraftV2 {
  const { plane, units, id } = ctx;
  const n = cplaneZAxis(plane);
  const name = truncated ? "TruncatedPyramid" : "Pyramid";
  const make = (sides: number, center?: Pt, radius?: number, topR?: number): ExactPointDraftV2 => {
    const prompt = !center
      ? `Base center of ${name.toLowerCase()} (NumSides=${sides}):`
      : radius === undefined
        ? "Base radius (or press Enter for 2m):"
        : truncated && topR === undefined
          ? "Top radius (or press Enter for 1m):"
          : "Height (or press Enter for 3m):";
    return {
      prompt,
      points: center ? [center] : [],
      options: { NumSides: String(sides) },
      planePolicy: "plane",
      pickConstraint: center && radius !== undefined && (!truncated || topR !== undefined)
        ? { kind: "surface-distance", basePoint: center, axis: n }
        : { kind: "cplane" },
      preview(p: Pt): InteractivePreview | null {
        if (!center || !finite(p)) return null;
        const guideLines: InteractivePreview["guideLines"] = [];
        if (radius === undefined) {
          const r = Math.max(1e-3, radialDist(p, center, plane));
          polygonEdges(guideLines, center, plane.xAxis, plane.yAxis, r, sides);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        if (truncated && topR === undefined) {
          const r = Math.max(1e-3, radialDist(p, center, plane));
          polygonEdges(guideLines, center, plane.xAxis, plane.yAxis, radius, sides);
          polygonEdges(guideLines, center, plane.xAxis, plane.yAxis, r, sides);
          return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R_top ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
        }
        const h = Math.max(1e-3, Math.abs(dotPt(sub(p, center), n)));
        const top = plus(center, n, h);
        const botPts = polygonEdges(guideLines, center, plane.xAxis, plane.yAxis, radius, sides);
        if (truncated && (topR ?? 0) > 1e-4) {
          const topPts = polygonEdges(guideLines, top, plane.xAxis, plane.yAxis, topR!, sides);
          for (let i = 0; i < sides; i++) guideLines.push({ from: botPts[i]!, to: topPts[i]! });
        } else {
          for (let i = 0; i < sides; i++) guideLines.push({ from: botPts[i]!, to: top });
        }
        return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `H ${formatMeasurement(h, 1, units)}`, dimensionAnchor: p };
      },
      step(input: ExactPointInputV2) {
        if (input.kind === "text") {
          const m = /^_?numsides\s*(?:=\s*|\s+)(\d+)$/i.exec(input.text.trim());
          if (m) {
            const s = Math.max(3, Math.min(64, Math.round(Number(m[1]))));
            return make(s, center, radius, topR);
          }
        }
        if (!center) {
          const p = input.kind === "point" ? input.point : input.kind === "text" ? parseTextPoint(input.text, plane, units) : undefined;
          return p && finite(p) ? make(sides, [...p]) : { error: prompt };
        }
        if (radius === undefined) {
          let r = 2;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: `${name}: enter a positive base radius.` };
            r = v;
          }
          if (!(r > 1e-4)) return { error: `${name}: base radius must be positive.` };
          return make(sides, center, r);
        }
        if (truncated && topR === undefined) {
          let r = radius * 0.5;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseModelLength(input.text.trim(), units);
            if (v === null || !Number.isFinite(v) || v < 0) return { error: `${name}: enter a non-negative top radius.` };
            r = v;
          }
          return make(sides, center, radius, r);
        }
        let h = 3;
        if (input.kind === "point") h = Math.abs(dotPt(sub(input.point, center), n));
        else if (input.kind === "text" && input.text.trim()) {
          const v = parseLen(input.text, units);
          if (!v) return { error: `${name}: enter a positive height.` };
          h = v;
        }
        if (!(h > 1e-4)) return { error: `${name}: height must be positive.` };
        return {
          command: {
            type: "pyramid",
            id,
            placement: frameOf(center, plane),
            sides,
            radius,
            height: h,
            top_radius: truncated ? (topR ?? 0) : 0,
          },
        };
      },
    };
  };
  return make(4);
}

function startEllipsoidV2(_raw: string, ctx: ExactPointContextV2): ExactPointDraftV2 {
  const { plane, units, id } = ctx;
  const n = cplaneZAxis(plane);
  const make = (center?: Pt, rx?: number, ry?: number): ExactPointDraftV2 => {
    const prompt = !center
      ? "Center of ellipsoid:"
      : rx === undefined
        ? "First axis radius X (or press Enter for 2m):"
        : ry === undefined
          ? "Second axis radius Y (or press Enter for 1.5m):"
          : "Third axis radius Z (or press Enter for 1m):";
    return {
      prompt,
      points: center ? [center] : [],
      options: {},
      planePolicy: "plane",
      pickConstraint: center && ry !== undefined ? { kind: "surface-distance", basePoint: center, axis: n } : { kind: "cplane" },
      preview(p: Pt): InteractivePreview | null {
        if (!center || !finite(p)) return null;
        const guideLines: InteractivePreview["guideLines"] = [];
        const r1 = rx ?? Math.max(1e-3, Math.abs(dotPt(sub(p, center), plane.xAxis)));
        const r2 = ry ?? Math.max(1e-3, rx !== undefined ? Math.abs(dotPt(sub(p, center), plane.yAxis)) : r1 * 0.75);
        const r3 = ry !== undefined ? Math.max(1e-3, Math.abs(dotPt(sub(p, center), n))) : r2 * 0.75;
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r1, r2);
        ringEdges(guideLines, center, plane.xAxis, n, r1, r3);
        ringEdges(guideLines, center, plane.yAxis, n, r2, r3);
        return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `${formatMeasurement(r1, 1, units)} × ${formatMeasurement(r2, 1, units)} × ${formatMeasurement(r3, 1, units)}`, dimensionAnchor: p };
      },
      step(input: ExactPointInputV2) {
        if (!center) {
          const p = input.kind === "point" ? input.point : input.kind === "text" ? parseTextPoint(input.text, plane, units) : undefined;
          return p && finite(p) ? make([...p]) : { error: prompt };
        }
        if (rx === undefined) {
          let r = 2;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: "Ellipsoid: enter a positive X radius." };
            r = v;
          }
          if (!(r > 1e-4)) return { error: "Ellipsoid: radius must be positive." };
          return make(center, r);
        }
        if (ry === undefined) {
          let r = rx * 0.75;
          if (input.kind === "point") r = Math.abs(dotPt(sub(input.point, center), plane.yAxis));
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: "Ellipsoid: enter a positive Y radius." };
            r = v;
          }
          if (!(r > 1e-4)) return { error: "Ellipsoid: radius must be positive." };
          return make(center, rx, r);
        }
        let rz = ry * 0.75;
        if (input.kind === "point") rz = Math.abs(dotPt(sub(input.point, center), n));
        else if (input.kind === "text" && input.text.trim()) {
          const v = parseLen(input.text, units);
          if (!v) return { error: "Ellipsoid: enter a positive Z radius." };
          rz = v;
        }
        if (!(rz > 1e-4)) return { error: "Ellipsoid: radius must be positive." };
        return {
          command: {
            type: "ellipsoid",
            id,
            placement: frameOf(center, plane),
            radius_x: rx,
            radius_y: ry,
            radius_z: rz,
          },
        };
      },
    };
  };
  return make();
}

function startParaboloidV2(_raw: string, ctx: ExactPointContextV2): ExactPointDraftV2 {
  const { plane, units, id } = ctx;
  const n = cplaneZAxis(plane);
  const make = (center?: Pt, radius?: number): ExactPointDraftV2 => {
    const prompt = !center
      ? "Base center of paraboloid:"
      : radius === undefined
        ? "Base radius (or press Enter for 2m):"
        : "Height (or press Enter for 3m):";
    return {
      prompt,
      points: center ? [center] : [],
      options: {},
      planePolicy: "plane",
      pickConstraint: center && radius !== undefined ? { kind: "surface-distance", basePoint: center, axis: n } : { kind: "cplane" },
      preview(p: Pt): InteractivePreview | null {
        if (!center || !finite(p)) return null;
        const guideLines: InteractivePreview["guideLines"] = [];
        const r = radius ?? Math.max(1e-3, radialDist(p, center, plane));
        ringEdges(guideLines, center, plane.xAxis, plane.yAxis, r);
        if (radius !== undefined) {
          const h = Math.max(1e-3, Math.abs(dotPt(sub(p, center), n)));
          const apex = plus(center, n, h);
          for (const dir of [plane.xAxis, plane.yAxis, plus([0, 0, 0], plane.xAxis, -1), plus([0, 0, 0], plane.yAxis, -1)]) {
            let prev = plus(center, dir, r);
            for (let i = 1; i <= 8; i++) {
              const t = i / 8;
              const next = plus(plus(center, dir, r * (1 - t)), n, h * (1 - (1 - t) * (1 - t)));
              guideLines.push({ from: prev, to: next });
              prev = next;
            }
          }
          return { curves: [], meshes: [], markers: [center, apex], guideLines, dimensionLabel: `R ${formatMeasurement(r, 1, units)} × H ${formatMeasurement(h, 1, units)}`, dimensionAnchor: p };
        }
        return { curves: [], meshes: [], markers: [center], guideLines, dimensionLabel: `R ${formatMeasurement(r, 1, units)}`, dimensionAnchor: p };
      },
      step(input: ExactPointInputV2) {
        if (!center) {
          const p = input.kind === "point" ? input.point : input.kind === "text" ? parseTextPoint(input.text, plane, units) : undefined;
          return p && finite(p) ? make([...p]) : { error: prompt };
        }
        if (radius === undefined) {
          let r = 2;
          if (input.kind === "point") r = radialDist(input.point, center, plane);
          else if (input.kind === "text" && input.text.trim()) {
            const v = parseLen(input.text, units);
            if (!v) return { error: "Paraboloid: enter a positive base radius." };
            r = v;
          }
          if (!(r > 1e-4)) return { error: "Paraboloid: radius must be positive." };
          return make(center, r);
        }
        let h = 3;
        if (input.kind === "point") h = Math.abs(dotPt(sub(input.point, center), n));
        else if (input.kind === "text" && input.text.trim()) {
          const v = parseLen(input.text, units);
          if (!v) return { error: "Paraboloid: enter a positive height." };
          h = v;
        }
        if (!(h > 1e-4)) return { error: "Paraboloid: height must be positive." };
        return {
          command: {
            type: "paraboloid",
            id,
            placement: frameOf(center, plane),
            radius,
            height: h,
          },
        };
      },
    };
  };
  return make();
}

export const solidExtraExactPointCommandsV2: Readonly<Record<string, ExactPointDefinitionV2>> = {
  Torus: { start: startTorusV2 },
  NurbsTorus: { start: startTorusV2 },
  NurbsSphere: { start: (raw, ctx) => startRoundSolidV2("Sphere", raw, ctx) },
  Tube: { start: startTubeV2 },
  TCone: { start: startTConeV2 },
  Pyramid: { start: (raw, ctx) => startPyramidV2(false, raw, ctx) },
  TruncatedPyramid: { start: (raw, ctx) => startPyramidV2(true, raw, ctx) },
  Ellipsoid: { start: startEllipsoidV2 },
  Paraboloid: { start: startParaboloidV2 },
};
