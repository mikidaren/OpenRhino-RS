import { viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { RhinoOptionsState, CurveData, ComponentDelta, TriMeshData, SubObjectSelection, InteractiveSessionState } from "../../../types/blueprint";
import type { Pt } from "../../../core/geometry/math";
import type { SnapCandidate } from "../../../viewport/osnap";
import type { ParsedCommand } from "../../../rhino/commands";
import { readPreselectedLineLength } from "../../rhino/ordinaryCurveEdits";
import { formatMeasurement } from "../../../core/measurement";
import type { PhysicalEdgePick } from "../../../viewport/marqueeSelect";
import type { GroupEditContext } from "../../../rhino/groupEdit";

export interface AnglePorts {
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  beginInteractiveSession: (commandName: string, options: Record<string, string>, targetIds: string[], sourceCurve?: CurveData | null | undefined, componentTransform?: { preview: (delta: ComponentDelta) => TriMeshData[]; finish: (delta: ComponentDelta) => void; } | undefined, facePlane?: { source: TriMeshData; face: SubObjectSelection; current: () => boolean; contains: (p: Pt) => boolean; intersect: (origin: Pt, direction: Pt, orthoFrom?: Pt | undefined) => Pt | undefined; snaps: SnapCandidate[]; fourthCorner: (picked: Pt[]) => SnapCandidate | undefined; eps: number; } | undefined, allowSketchCircleFace?: boolean, useRhinoRectanglePlaneDefault?: boolean, ownsExactPrimitive?: (() => boolean) | undefined) => InteractiveSessionState;
}
export interface AngleInput {
  parsed: ParsedCommand;
  name: string;
}

export function routeAngle(ports: AnglePorts, input: AngleInput): CommandRouteResult {
  const {
    rhinoOptionsRef, log, beginInteractiveSession,
  } = ports;
  const { parsed, name } = input;
  if (name === "Angle") {
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (viewportInteractionProfile() !== "rhino") {
      log("info", zh ? "Angle：四点测角仅在 Rhino 操作习惯下可用。" : "Angle: four-point measurement is available in Rhino controls only.");
    } else if (parsed.inMacro || parsed.hasExplicitArgs) {
      log("info", zh ? "Angle：单独运行 Angle，然后在视口拾取四点；暂不支持参数或 TwoObjects。"
        : "Angle: run Angle by itself and pick four viewport points. Arguments and TwoObjects are not supported.");
    } else {
      beginInteractiveSession("Angle", {}, []);
    }
    return;
  }
  return NEXT_COMMAND;
}

export interface MeasurementPorts {
  physicalEdgeRef: React.MutableRefObject<readonly PhysicalEdgePick[]>;
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  selectedClippingSectionIdRef: React.MutableRefObject<string | null>;
  selectedLightIdRef: React.MutableRefObject<string | null>;
  selectedAnnotationIdRef: React.MutableRefObject<string | null>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  refuseRectangleLegacyEdit: (command: string, ids: readonly string[]) => boolean;
  resolveSelectedCurves: () => CurveData[];
}
export interface MeasurementInput {
  parsed: ParsedCommand;
  name: string;
}

export function routeMeasurement(ports: MeasurementPorts, input: MeasurementInput): CommandRouteResult {
  const {
    physicalEdgeRef, nativeSubDSelectionRef, groupEditCtxRef, rhinoOptionsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, subObjectRef, selectedClippingSectionIdRef, selectedLightIdRef,
    selectedAnnotationIdRef, log, refuseRectangleLegacyEdit, resolveSelectedCurves,
  } = ports;
  const { parsed, name } = input;
  if (["Copy","Delete","Group","AddToGroup","Block","Move","Rotate","Scale","Scale1D","Scale2D","Mirror","Twist",
       "Array","ArrayLinear","ArrayPolar","ChangeLayer","ChangeToCurrentLayer","SetMaterial"].includes(name) &&
      refuseRectangleLegacyEdit(name,[...selectedMeshIdsRef.current,...(subObjectRef.current?[subObjectRef.current.meshId]:[])])) return;
  if (name === "Length" && viewportInteractionProfile() === "rhino") {
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (parsed.inMacro || parsed.hasExplicitArgs) {
      log("info", zh ? "Length：先选中一条直线，再单独运行 Length；仅使用文档单位，不接受参数。"
        : "Length: preselect one Line and run Length without arguments. The result uses document units.");
      return;
    }
    const picked = selectedCurveIdsRef.current;
    const otherSelection = !!(selectedMeshIdsRef.current.length || subObjectRef.current || physicalEdgeRef.current.length ||
      nativeSubDSelectionRef.current.length || selectedAnnotationIdRef.current || selectedLightIdRef.current ||
      selectedClippingSectionIdRef.current || groupEditCtxRef.current);
    const measurement = readPreselectedLineLength(picked, otherSelection, resolveSelectedCurves);
    if (measurement.kind === "measured") {
      log("result", `Length ${measurement.name}: ${formatMeasurement(measurement.metres, 1, rhinoOptionsRef.current.units)}`);
    } else if (measurement.kind === "unavailable") {
      log("info", zh ? "Length：所选直线已隐藏、锁定或不存在。请重新选择。"
        : "Length: the selected Line is unavailable. Select a visible, unlocked Line again.");
    } else if (measurement.kind === "unsupported") {
      log("info", zh ? "Length：仅支持由两个不同端点定义的开放直线。"
        : "Length: only an open Line with two distinct, finite endpoints is supported.");
    } else {
      log("info", zh ? "Length：先只选中一条可见且未锁定的直线，再运行 Length。"
        : "Length: first select one visible, unlocked Line on its own, then run Length.");
    }
    return;
  }
  return NEXT_COMMAND;
}
