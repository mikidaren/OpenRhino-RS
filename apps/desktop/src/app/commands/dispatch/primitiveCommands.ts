import { createCurvePrimitive, createPrimitiveMesh } from "../../../api/bridge";
import { validRhinoLineLength } from "../../../rhino/interactive";
import type { Pt } from "../../types";
import { CURVE_KINDS, MESH_COLORS, PRIMITIVE_KINDS } from "../../constants";
import { collectArgPoints, findOptString } from "../../sceneHelpers";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { AppLanguage } from "../../../i18n/index";
import type { TriMeshData, CurveData, ComponentDelta, SubObjectSelection, InteractiveSessionState } from "../../../types/blueprint";
import type { SubDCage } from "../../../core/geometry/subdKey";
import type { SnapCandidate } from "../../../viewport/osnap";

export interface PrimitivesPorts {
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  lang: AppLanguage;
  finishCreatedMesh: (mesh: TriMeshData, label: string, color?: [number, number, number] | undefined, subD?: SubDCage | undefined, selection?: "preserve-curves" | "mesh-only") => TriMeshData;
  finishCreatedCurve: (curve: CurveData, label: string) => CurveData;
  beginInteractiveSession: (commandName: string, options: Record<string, string>, targetIds: string[], sourceCurve?: CurveData | null | undefined, componentTransform?: { preview: (delta: ComponentDelta) => TriMeshData[]; finish: (delta: ComponentDelta) => void; } | undefined, facePlane?: { source: TriMeshData; face: SubObjectSelection; current: () => boolean; contains: (p: Pt) => boolean; intersect: (origin: Pt, direction: Pt, orthoFrom?: Pt | undefined) => Pt | undefined; snaps: SnapCandidate[]; fourthCorner: (picked: Pt[]) => SnapCandidate | undefined; eps: number; } | undefined, allowSketchCircleFace?: boolean, useRhinoRectanglePlaneDefault?: boolean, ownsExactPrimitive?: (() => boolean) | undefined) => InteractiveSessionState;
}
export interface PrimitivesInput {
  ownsAiSession: (() => boolean) | undefined;
  name: string;
  pendingEditCurrent: () => boolean;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  centerVec: (fallback?: Pt) => Pt;
}

export function routePrimitives(ports: PrimitivesPorts, input: PrimitivesInput): CommandRouteResult {
  const {
    log, lang, finishCreatedMesh, finishCreatedCurve, beginInteractiveSession,
  } = ports;
  const { ownsAiSession, name, pendingEditCurrent, options, num, centerVec } = input;
  /* ---- Primitives (Box/Cylinder/Sphere/Cone/Torus/Plane) ---- */
  const primKind = PRIMITIVE_KINDS[name];
  if (primKind) {
    if (!pendingEditCurrent() || ownsAiSession?.() === false) return;
    const mesh = createPrimitiveMesh(primKind, { ...options });
    finishCreatedMesh(mesh, name, MESH_COLORS[name]);
    return;
  }

  /* ---- Curves ---- */
  const curveKind = CURVE_KINDS[name];
  if (curveKind) {
    const opts: Record<string, number | Pt | string> = { ...options };
    if (name === "Polyline" || name === "InterpCrv") {
      const pts = findOptString(options, ["Points", "Pts"]) ?? collectArgPoints(options);
      if (pts) opts.Points = pts;
    }
    const curve = createCurvePrimitive(curveKind, opts);
    if (name === "Line") {
      const [from, to] = curve.points;
      if (!from || !to || !validRhinoLineLength(Math.hypot(to.x - from.x, to.y - from.y, to.z - from.z))) {
        log("error", lang === "zh-CN" ? "直线的起点与终点必须不同。" : "Line requires two distinct endpoints.");
        return;
      }
    }
    finishCreatedCurve(curve, name);
    return;
  }

  /* ---- Solid-from-curve / curve utilities (non-interactive commands) ---- */
  /* ---- Circle3Pt ---- */
  if (name === "Circle3Pt") {
    const pts = findOptString(options, ["Points", "Pts"]) ?? collectArgPoints(options);
    if (pts) {
      const numbers = pts.split(/[,;\s]+/).map(Number).filter(Number.isFinite);
      if (numbers.length >= 6) {
        const a = numbers.slice(0, 3) as Pt;
        const b = numbers.slice(3, 6) as Pt;
        const c = numbers.slice(6, 9) as Pt;
        if (numbers.length >= 9) {
          const ab: Pt = [b[0]-a[0], b[1]-a[1], b[2]-a[2]];
          const ac: Pt = [c[0]-a[0], c[1]-a[1], c[2]-a[2]];
          const cross: Pt = [ab[1]*ac[2]-ab[2]*ac[1], ab[2]*ac[0]-ab[0]*ac[2], ab[0]*ac[1]-ab[1]*ac[0]];
          const normal = Math.hypot(...cross) || 1;
          const d = 2 * normal;
          const center: Pt = [
            (cross[1]*ac[2]-cross[2]*ac[1]) / d + a[0],
            (cross[2]*ac[0]-cross[0]*ac[2]) / d + a[1],
            (cross[0]*ac[1]-cross[1]*ac[0]) / d + a[2],
          ];
          const centerV: Pt = [a[0]-center[0], a[1]-center[1], a[2]-center[2]];
          const radius = Math.hypot(...centerV);
          finishCreatedCurve(createCurvePrimitive("circle", { Radius: radius, Center: center }), "Circle3Pt");
          return;
        }
        const mid: Pt = [(a[0]+b[0])/2, (a[1]+b[1])/2, (a[2]+b[2])/2];
        const radius = Math.hypot(b[0]-a[0], b[1]-a[1], b[2]-a[2]) / 2;
        finishCreatedCurve(createCurvePrimitive("circle", { Radius: radius, Center: mid }), "Circle3Pt");
        return;
      }
    }
    log("info", "Circle3Pt: insufficient 3-point data — switching to interactive Circle.");
    beginInteractiveSession("Circle", { ...options }, []);
    return;
  }
  if (name === "CircleDiameter") {
    const diameter = num(["Diameter", "D"], 10);
    finishCreatedCurve(
      createCurvePrimitive("circle", { Radius: diameter / 2, Center: centerVec() }),
      "CircleDiameter",
    );
    return;
  }
  if (name === "RectCenter") {
    const width = num(["Width", "W"], 10);
    const height = num(["Height", "H", "Depth", "D"], 10);
    finishCreatedCurve(
      createCurvePrimitive("rectangle", { Width: width, Height: height, Center: centerVec() }),
      "Rectangle",
    );
    log("info", "RectCenter: Rectangle created with Center = Yes.");
    return;
  }
  if (name === "Point" || name === "Points") {
    const pts = findOptString(options, ["Points", "Pts"]) ?? collectArgPoints(options);
    const list = pts
      ? (pts.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number)
      : centerVec().flat();
    const labels = name === "Points" ? "Points" : "Point";
    for (let i = 0; i + 2 < list.length; i += 3) {
      const p = { x: list[i] as number, y: list[i + 1] as number, z: list[i + 2] as number };
      finishCreatedCurve(
        { points: [p, { x: p.x, y: p.y, z: p.z }], closed: false, kind: "Line" },
        labels,
      );
    }
    return;
  }
  return NEXT_COMMAND;
}
