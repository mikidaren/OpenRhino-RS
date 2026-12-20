import type { useRevolveSubD } from "../../../rhino/useRevolveSubD";
import { stageExplodedCurves } from "../../rhino/ordinaryCurveEdits";
import { revolveFields } from "../../../rhino/useRevolveSubD";
import { createCurvePrimitive, pipeCurveLocal } from "../../../api/bridge";
import { MESH_COLORS } from "../../constants";
import { loftCurvesLocal, revolveCurveMeshLocal, uid } from "../../sceneHelpers";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { SubObjectSelection, RhinoOptionsState, CurveData, TriMeshData } from "../../../types/blueprint";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { CPlaneState } from "../../../viewport/cplane";
import type { ObjectGroup, BlockInstance } from "../../appHelpers";
import type { DocSnapshot, Pt } from "../../types";
import type { AppLanguage } from "../../../i18n/index";
import type { SubDCage } from "../../../core/geometry/subdKey";
import type { ParsedCommand } from "../../../rhino/commands";

export interface CurveSolidsPorts {
  syncNativeSubDSelection: (items: SubObjectSelection[]) => void;
  stopSubDPostSelect: () => void;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneCurvesRef: { readonly current: CurveData[]; };
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  activeLayerRef: React.MutableRefObject<string>;
  cplaneRef: React.MutableRefObject<CPlaneState>;
  groupsRef: React.MutableRefObject<ObjectGroup[]>;
  blockInstancesRef: React.MutableRefObject<BlockInstance[]>;
  repeatingRef: React.MutableRefObject<boolean>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  lang: AppLanguage;
  beginRevolve: ReturnType<typeof useRevolveSubD>["begin"];
  resolveSelectedCurves: () => CurveData[];
  resolveSelectedCurve: () => CurveData | null;
  uniqueCurveName: (base: string) => string;
  finishCreatedMesh: (mesh: TriMeshData, label: string, color?: [number, number, number] | undefined, subD?: SubDCage | undefined, selection?: "preserve-curves" | "mesh-only") => TriMeshData;
  cancelInteractiveSession: (message?: string, preserveSelection?: boolean) => void;
}
export interface CurveSolidsInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  centerVec: (fallback?: Pt) => Pt;
  subdCageToMesh: (cage: SubDCage, id: string) => TriMeshData;
  createSubDObject: (cage: SubDCage) => TriMeshData;
}

export function routeCurveSolids(ports: CurveSolidsPorts, input: CurveSolidsInput): CommandRouteResult {
  const {
    syncNativeSubDSelection, stopSubDPostSelect, groupEditCtxRef, rhinoOptionsRef, sceneCurvesRef,
    sceneMeshesRef, hiddenCurveIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef,
    activeLayerRef, cplaneRef, groupsRef, blockInstancesRef, repeatingRef, log, commit, lang,
    beginRevolve, resolveSelectedCurves, resolveSelectedCurve, uniqueCurveName, finishCreatedMesh,
    cancelInteractiveSession,
  } = ports;
  const { parsed, name, options, num, centerVec, subdCageToMesh, createSubDObject } = input;
  if (name === "Explode") {
    const curves = resolveSelectedCurves();
    if (curves.length === 0) {
      log("error", "Explode: select a polyline/rectangle/polygon curve first.");
      return;
    }
    const selected = new Set(selectedCurveIdsRef.current);
    const changedSelection = selectedMeshIdsRef.current.length ||
      selected.size !== selectedCurveIdsRef.current.length || selected.size !== curves.length ||
      new Set(curves.map(c => c.id)).size !== selected.size;
    const owned = groupEditCtxRef.current ||
      groupsRef.current.some(g => g.ids.some(id => selected.has(id))) ||
      blockInstancesRef.current.some(b => b.objectIds.some(id => selected.has(id)));
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (changedSelection || owned) {
      log("error", zh ? "Explode：请重新选择独立、可编辑的曲线，不要选择组或图块中的成员。所有原曲线均保留。"
        : "Explode: reselect standalone editable curves outside groups and blocks. No curves were changed.");
      return;
    }
    const segments = stageExplodedCurves(
      curves, [...sceneCurvesRef.current.map(c => c.id), ...sceneMeshesRef.current.map(m => m.id)],
      () => uid("crv"), () => uniqueCurveName("Line"), activeLayerRef.current,
    );
    if (!segments) {
      log("error", zh ? "Explode：请只选有效且没有重复顶点的折线、矩形或多边形。所有原曲线均保留。"
        : "Explode: select only valid polylines, rectangles, or polygons without repeated vertices. No curves were changed.");
      return;
    }
    if (!commit({
      sceneCurves: [
        ...sceneCurvesRef.current.filter(c => !selected.has(c.id ?? "")),
        ...segments,
      ],
      selectedCurveIds: segments.map(c => c.id),
    })) return;
    log("result", `Explode: created ${segments.length} line segment(s).`);
    return;
  }

  if (name === "Pipe") {
    // Preserve Pipe's single-curve convenience and default helix.
    const curves = sceneCurvesRef.current;
    let profile = resolveSelectedCurves()[0] ??
      (!repeatingRef.current && curves.length === 1 ? curves[0] : undefined);
    if (!profile) {
      profile = createCurvePrimitive("helix", { Radius: 5, Height: 20, Turns: 3, Center: [0, 0, 0] });
      log("info", `${name}: no curve selected — using a default profile.`);
    }
    const radius = num(["Radius", "R"], 1);
    const mesh = pipeCurveLocal(profile, radius);
    finishCreatedMesh(mesh, name, MESH_COLORS[name]);
    return;
  }

  if (name === "Revolve" && (options.Output ?? "Surface").toLowerCase() !== "surface") return (async () => {
    const profiles = resolveSelectedCurves();
    const profile = profiles[0];
    if (profiles.length !== 1 || !profile?.id) {
      log("info", "Revolve Output=SubD: select one editable profile first.");
      return;
    }
    try {
      const fields = revolveFields(parsed.rawArgs);
      const { revolveSubD } = await import("../../../core/geometry/revolveSubD");
      cancelInteractiveSession();
      stopSubDPostSelect();
      syncNativeSubDSelection([]);
      beginRevolve(fields, {
        profile, normal: () => cplaneRef.current, build: revolveSubD,
        previewId: uid("revolve-preview"), mesh: subdCageToMesh, commit: createSubDObject,
        current: () => {
          const valid = sceneCurvesRef.current.includes(profile) &&
            !hiddenCurveIdsRef.current.includes(profile.id!) && !lockedCurveIdsRef.current.includes(profile.id!);
          if (!valid) log("info", "Revolve: profile changed or unavailable; preview discarded.");
          return valid;
        },
      });
    } catch (e) { log("info", e instanceof Error ? e.message : String(e)); }
    return;
  })();
  if (name === "Revolve") {
    let profile = resolveSelectedCurve();
    if (!profile) {
      profile = {
        points: [
          { x: 5, y: 0, z: 0 },
          { x: 5, y: 0, z: 10 },
        ],
        closed: false,
        kind: "Line",
      };
      log("info", "Revolve: no profile curve — using a default vertical profile at x=5.");
    }
    const angle = num(["Angle", "AngleDeg"], 360);
    const mesh = revolveCurveMeshLocal(profile, centerVec(), angle);
    finishCreatedMesh(mesh, name, MESH_COLORS[name]);
    return;
  }

  if (name === "Loft") {
    const order = new Map(selectedCurveIdsRef.current.map((id, i) => [id, i]));
    const picked = resolveSelectedCurves().sort((a, b) => (order.get(a.id ?? "") ?? 0) - (order.get(b.id ?? "") ?? 0));
    const mesh = loftCurvesLocal(picked);
    if (!mesh.indices.length) {
      log("info", lang === "zh-CN" ? "Loft：请按顺序选择至少两条有效截线，不要混用开放和闭合曲线。" : "Loft: select at least two valid profiles in order; do not mix open and closed curves.");
      return;
    }
    finishCreatedMesh(mesh, name, MESH_COLORS[name]);
    log("info", lang === "zh-CN" ? `已放样 ${picked.length} 条截线。` : `Lofted ${picked.length} profiles.`);
    return;
  }
  return NEXT_COMMAND;
}
