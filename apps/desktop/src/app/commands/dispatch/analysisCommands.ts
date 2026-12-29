import type { CommandLog } from "./commandContracts";
import { canMeasureVolume } from "../../../core/meshVolumeGate";
import { computeMeshStats } from "../../../api/bridge";
import { formatMeasurement,formatCoordinateTriple } from "../../../core/measurement";
import type { AnalysisOverlayState } from "../../../viewport/analysisModes";
import { whatCurveLabel } from "../../../rhino/circularSamples";
import { planPropertyScope } from "../../rhino/propertyScope";
import { explicitDistance,distanceReport } from "../../../rhino/distanceExplicit";
import type { Vec3,RhinoOptionsState,CurveData,TriMeshData } from "../../../types/blueprint";
import type { Pt } from "../../types";
import { findOptString } from "../../sceneHelpers";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { SubDCage } from "../../../core/geometry/subdKey";
import type { ParsedCommand } from "../../../rhino/commands";

export interface AnalysisPorts {
  setAnalysisOverlays: React.Dispatch<React.SetStateAction<AnalysisOverlayState>>;
  analysisOverlaysRef: React.MutableRefObject<AnalysisOverlayState>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneCurvesRef: { readonly current: CurveData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  deletedMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  activeLayerRef: React.MutableRefObject<string>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  log: CommandLog;
  allMeshesNow: () => TriMeshData[];
}
export interface AnalysisInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
}

export function routeAnalysis(ports: AnalysisPorts, input: AnalysisInput): CommandRouteResult {
  const {
    setAnalysisOverlays, analysisOverlaysRef, rhinoOptionsRef, sceneCurvesRef, hiddenMeshIdsRef,
    deletedMeshIdsRef, hiddenCurveIdsRef, exactRegistry, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, lockedCurveIdsRef, activeLayerRef, subdCagesRef, log, allMeshesNow,
  } = ports;
  const { parsed, name, options } = input;
  /* ---- Analysis ---- */
  /* Stored values are metres; display in rhinoOptionsRef.current.units. */
  if (name === "What" || name === "Volume" || name === "Area" || name === "BoundingBox") {
    const allMeshes = allMeshesNow();
    const allCurves = sceneCurvesRef.current;
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    const scope = planPropertyScope(name, {
      meshes: allMeshes,
      curves: allCurves,
      selectedMeshIds: selectedMeshIdsRef.current,
      selectedCurveIds: selectedCurveIdsRef.current,
      blockedMeshIds: [...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current, ...deletedMeshIdsRef.current],
      blockedCurveIds: [...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current],
    });
    if (scope.kind === "empty" || scope.kind === "unavailable") {
      log("info", scope.kind === "empty" ? `${name}: no objects in the scene yet.` :
        zh ? `${name}：当前选区没有可检查的对象。` : `${name}: no available objects in the current selection.`);
      return;
    }
    if (scope.kind === "overview") {
      const blockedMeshes = new Set([...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current, ...deletedMeshIdsRef.current]);
      const blockedCurves = new Set([...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]);
      const layerCount = new Set([
        ...allMeshes.filter(m => !blockedMeshes.has(m.id)),
        ...allCurves.filter(c => !c.id || !blockedCurves.has(c.id)),
      ].map(object => object.layer || "Default")).size;
      log("info", `What: ${scope.meshCount} mesh(es), ${scope.curveCount} curve(s) on ${layerCount} layer(s) — select objects for per-object detail.`);
      return;
    }
    if (scope.kind === "curvesUnsupported") {
      log("info", zh ? `${name}：暂不支持测量曲线。未测量其他对象。` :
        `${name}: curve measurement is not supported. No other objects were measured.`);
      return;
    }
    const {meshes, curves, excludedCurves} = scope;
    const curveNote = excludedCurves ? (zh ? ` 未计入 ${excludedCurves} 条选中曲线。` :
      ` ${excludedCurves} selected curve(s) not included.`) : "";
    if (name === "What") {
      for (const c of curves) {
        let length = 0;
        for (let i = 1; i < c.points.length; i += 1) {
          const a = c.points[i - 1] as Vec3;
          const b = c.points[i] as Vec3;
          length += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
        }
        if (c.closed && c.points.length > 1) {
          const a = c.points[c.points.length - 1] as Vec3;
          const b = c.points[0] as Vec3;
          length += Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
        }
        const label = whatCurveLabel(c, rhinoOptionsRef.current.appearance.language === "zh-CN");
        log("result", `What ${label.name} [${c.layer || activeLayerRef.current}]: ${label.type} · ${c.points.length} points · ${c.closed ? "closed" : "open"} · length ${formatMeasurement(length, 1, rhinoOptionsRef.current.units)}`);
      }
    }
    if (meshes.length === 0) return;
    let totalVolume = 0;
    let skippedVolumes = 0;
    let totalArea = 0;
    const unionMin: Pt = [Infinity, Infinity, Infinity];
    const unionMax: Pt = [-Infinity, -Infinity, -Infinity];
    for (const mesh of meshes) {
      const stats = computeMeshStats(mesh);
      const cage = name === "What" || name === "Volume" ? subdCagesRef.current.get(mesh.id) : undefined;
      const authority=exactRegistry.current?.get(mesh.id);
      if(authority) stats.volume=authority.volume;
      const unavailable = (name==="What" || name==="Volume") && (authority
        ? !(Number.isFinite(authority.volume) && authority.volume>0) : !canMeasureVolume(mesh,stats.volume,cage));
      const reason = cage ? "open or invalid SubD" : "open or unverified mesh";
      if (unavailable) skippedVolumes++;
      else totalVolume += Math.abs(stats.volume);
      totalArea += stats.area;
      for (let i = 0; i < 3; i += 1) {
        unionMin[i] = Math.min(unionMin[i] as number, stats.min[i] as number);
        unionMax[i] = Math.max(unionMax[i] as number, stats.max[i] as number);
      }
      if (name === "What") {
        log(
          "result",
          `What ${mesh.name} [${mesh.layer}]: ${stats.vertices} verts · ${stats.triangles} tris · ` +
            `volume ${cage && !unavailable ? "estimate " : ""}${unavailable ? "N/A (" + reason + ")" : formatMeasurement(Math.abs(stats.volume), 3, rhinoOptionsRef.current.units)} · area ${formatMeasurement(stats.area, 2, rhinoOptionsRef.current.units)} · ` +
            `bbox ${formatCoordinateTriple(stats.min, rhinoOptionsRef.current.units)} → ${formatCoordinateTriple(stats.max, rhinoOptionsRef.current.units)} (center ${formatCoordinateTriple(stats.center, rhinoOptionsRef.current.units)})`,
        );
      } else if (name === "Volume") {
        if (unavailable) log("info", `Volume ${mesh.name}: N/A (${reason}).`);
        else log("result", `Volume ${mesh.name}: ${cage ? "mesh estimate " : ""}${formatMeasurement(Math.abs(stats.volume), 3, rhinoOptionsRef.current.units)} (signed ${formatMeasurement(stats.volume, 3, rhinoOptionsRef.current.units)})`);
      } else if (name === "Area") {
        log("result", `Area ${mesh.name}: ${formatMeasurement(stats.area, 2, rhinoOptionsRef.current.units)}`);
      }
    }
    if (name === "Volume") {
      if (skippedVolumes === meshes.length) log("info", `Volume total: N/A (${skippedVolumes} open or unverified objects).${curveNote}`);
      else if (skippedVolumes) log("info", `Volume total: ${formatMeasurement(totalVolume, 3, rhinoOptionsRef.current.units)} (measured only ${meshes.length-skippedVolumes}/${meshes.length}).${curveNote}`);
      else log("result", `Volume total: ${formatMeasurement(totalVolume, 3, rhinoOptionsRef.current.units)} across ${meshes.length} object(s).${curveNote}`);
    } else if (name === "Area") {
      log("result", `Area total: ${formatMeasurement(totalArea, 2, rhinoOptionsRef.current.units)} across ${meshes.length} object(s).${curveNote}`);
    } else if (name === "BoundingBox") {
      const size: Pt = [
        (unionMax[0] as number) - (unionMin[0] as number),
        (unionMax[1] as number) - (unionMin[1] as number),
        (unionMax[2] as number) - (unionMin[2] as number),
      ];
      log(
        "result",
        `BoundingBox (${meshes.length} object(s)): min ${formatCoordinateTriple(unionMin, rhinoOptionsRef.current.units)} · max ${formatCoordinateTriple(unionMax, rhinoOptionsRef.current.units)} · size ${formatCoordinateTriple(size, rhinoOptionsRef.current.units)}`,
      );
    }
    return;
  }

  if (name === "Distance") {
    const units=rhinoOptionsRef.current.units;
    const measurement=explicitDistance(parsed.rawArgs,units);
    if (!measurement) {
      log("error", "Distance: use From=x,y,z To=x,y,z, or run Distance on its own and pick two points.");
      return;
    }
    const {from,to,length}=measurement;
    log("result", distanceReport(from,to,length,units));
    return;
  }

  /* ---- Analysis overlays: ShowEdges / CurvatureGraph / Dir ---- */
  if (name === "ShowEdges" || name === "CurvatureGraph" || name === "Dir") {
    const prev = analysisOverlaysRef.current;
    let next: AnalysisOverlayState;
    if (name === "ShowEdges") {
      const modeRaw = (findOptString(options, ["Mode"]) ?? "toggle").trim().toLowerCase();
      const value =
        modeRaw === "on" || modeRaw === "true" || modeRaw === "yes"
          ? true
          : modeRaw === "off" || modeRaw === "false" || modeRaw === "no"
            ? false
            : !prev.nakedEdges;
      next = { ...prev, nakedEdges: value };
      log("result", `ShowEdges: naked-edge overlay ${value ? "ON" : "OFF"} (magenta = boundary edges).`);
    } else if (name === "CurvatureGraph") {
      next = { ...prev, curvatureGraph: !prev.curvatureGraph };
      log("result", `CurvatureGraph: comb hairlines ${next.curvatureGraph ? "ON" : "OFF"}.`);
    } else {
      const flipRaw = (findOptString(options, ["Flip"]) ?? "").trim().toLowerCase();
      /* Options always carry defaults; only `Flip=...` typed by the user flips. */
      const hasFlip = /(^|\s)\(?flip\s*=/i.test(parsed.rawArgs);
      const flipValue = flipRaw === "true" || flipRaw === "1" || flipRaw === "yes" || flipRaw === "on";
      next = hasFlip
        ? { ...prev, dir: true, dirFlip: flipValue }
        : { ...prev, dir: !prev.dir };
      log(
        "result",
        `Dir: normal arrows ${next.dir ? "ON" : "OFF"}${next.dir ? ` (${next.dirFlip ? "flipped inward" : "outward"})` : ""}.`,
      );
    }
    analysisOverlaysRef.current = next;
    setAnalysisOverlays(next);
    return;
  }

  /* ---- Mesh editing: Weld / Unweld / ReduceMesh / FillMeshHoles / RepairMesh ---- */
  return NEXT_COMMAND;
}
