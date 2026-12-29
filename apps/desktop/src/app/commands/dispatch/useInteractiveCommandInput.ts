import { useCallback, useEffect } from "react";
import { installSketchCopyToggle } from "../../../viewport/sketchCopyToggle";
import { validSketchLockPreview,type SketchAxisLock } from "../../../viewport/sketchAxis";
import { isSketchMoveDirectionStep,type createSketchMoveDirection } from "../../rhino/sketchMoveDirection";
import { viewportInteractionGeneration,viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { parseModelLength } from "../../../core/measurement";
import { applyInteractiveTextInput,type SessionStepOutcome } from "../../../rhino/interactive";
import type { Pt } from "../../types";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import type { RhinoOptionsState,InteractiveSessionState,TriMeshData,CurveData } from "../../../types/blueprint";
import type { AppLanguage } from "../../../i18n/index";

interface UseInteractiveCommandInputPorts {
  setCursorPos: React.Dispatch<React.SetStateAction<[number, number, number]>>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  setHoverPoint: React.Dispatch<React.SetStateAction<Pt>>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  sketchAxisLock: React.MutableRefObject<SketchAxisLock | null>;
  sketchMoveDirection: ReturnType<typeof createSketchMoveDirection>;
  hoverPointRef: React.MutableRefObject<Pt>;
  viewportElevatorRef?: React.MutableRefObject<import("../../../viewport/rhinoPointModifiers").ViewportElevatorHandle | null>;
  log: (kind: "error" | "command" | "info" | "result", text: string, warnings?: readonly string[] | undefined) => void;
  lang: AppLanguage;
  allMeshesNow: () => TriMeshData[];
  exactTransformText?: (raw:string,cursor:Pt)=>boolean;
  applyInteractiveOutcome: (outcome: SessionStepOutcome, edgeReceipt?: Readonly<{ curve: CurveData; segmentIndex: number; point: Pt; }> | undefined, rimReceipt?: Readonly<{ source: TriMeshData; edgeId: string; t: number; point: [number, number, number]; }> | undefined) => void;
}

export function useInteractiveCommandInput(ports: UseInteractiveCommandInputPorts) {
  const {
    setCursorPos, documentStore, rhinoOptionsRef, setHoverPoint, activeLayerRef, interactiveSessionRef,
    sketchAxisLock, sketchMoveDirection, hoverPointRef, viewportElevatorRef, log, lang, allMeshesNow,
    applyInteractiveOutcome, exactTransformText,
  } = ports;
  const getSketchMoveScope = useCallback(() => ({
    document: documentStore.session, revision: documentStore.revision, viewport: viewportInteractionGeneration(),
  }), [documentStore]);

  const handleInteractiveHover = useCallback((point: Pt) => {
    hoverPointRef.current = point;
    setHoverPoint(point);
    setCursorPos(point);
    const session = interactiveSessionRef.current;
    session?.exactCurveConstruction?.hover?.(point);
    if (viewportInteractionProfile() === "sketchup" && isSketchMoveDirectionStep(session)) {
  sketchMoveDirection.preview(session, point, getSketchMoveScope());
    }
  }, [getSketchMoveScope, sketchMoveDirection]);

  const handleInteractiveText = useCallback(
    (raw: string) => {
  const session = interactiveSessionRef.current;
  if (!session) return;
  if(viewportElevatorRef?.current?.commitDistance(raw,rhinoOptionsRef.current.units))return;
  if(session.protectedObjectPick){
    if(!raw.trim())session.protectedObjectPick.finish();
    else log("info",session.commandName+": click candidates, then press Enter or Esc.");
    return;
  }
  if(session.exactCurveConstruction){session.exactCurveConstruction.text(raw,hoverPointRef.current??undefined);return;}
  if(session.exactDocumentText?.(raw))return;
  if(!raw.trim()&&session.exactDocumentFinish){session.exactDocumentFinish();return;}
  if(exactTransformText){
    const lock = sketchAxisLock.current;
    const units = rhinoOptionsRef.current.units;
    const bareLen = session.commandName === "Move" && session.pickedPoints.length >= 1 && parseModelLength(raw, units) !== null;
    if (bareLen && lock?.session === session &&
        !validSketchLockPreview(session.pickedPoints[session.pickedPoints.length - 1]!, hoverPointRef.current, lock)) {
      log("info", lang === "zh-CN"
        ? "请移动鼠标或旋转视图，沿锁定轴预览后再输入长度。"
        : "Move the pointer or orbit to preview the locked direction before typing a length.");
      return;
    }
    const scope = bareLen && viewportInteractionProfile() === "sketchup" && isSketchMoveDirectionStep(session)
      ? getSketchMoveScope() : null;
    let exactCursor = hoverPointRef.current;
    if (scope) {
      const direction = sketchMoveDirection.cursor(session, raw, units, scope, lock?.session === session ? exactCursor : undefined);
      if (direction.kind === "need-direction") {
        log("info", lang === "zh-CN"
          ? "移动：先移动鼠标预览方向，再输入距离。也可输入目标坐标。"
          : "Move: point in the intended direction before typing a distance, or enter the target coordinates.");
        return;
      }
      if (direction.kind === "aimed") exactCursor = direction.cursor;
    }
    if(exactTransformText(raw,exactCursor))return;
  }
  if(session.viewportPointFrame){log("info",session.commandName+": pick "+(session.commandName==="Angle"?"four":"two")+" points in the viewport, or press Esc.");return;} if(session.commandName==="ExtrudeContour"){log("info","ExtrudeContour: use the contour controls to set height and finish.");return;} if(session.commandName==="ComponentInsert"){
    log("info",lang==="zh-CN"?"请在视口拾取组件插入点，或按 Esc 取消。":"Click the insertion point in the viewport, or press Esc to cancel.");
    return;
  }
  const lock = sketchAxisLock.current;
  if (lock?.session === session && parseModelLength(raw, rhinoOptionsRef.current.units) !== null &&
      !validSketchLockPreview(session.pickedPoints[session.pickedPoints.length - 1]!, hoverPointRef.current, lock)) {
    log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? "请移动鼠标或旋转视图，沿锁定轴预览后再输入长度。"
      : "Move the pointer or orbit to preview the locked direction before typing a length.");
    return;
  }
  const units = rhinoOptionsRef.current.units;
  const scope = viewportInteractionProfile() === "sketchup" && isSketchMoveDirectionStep(session)
    ? getSketchMoveScope() : null;
  let cursor = hoverPointRef.current;
  if (scope) {
    const direction = sketchMoveDirection.cursor(session, raw, units, scope, lock?.session === session ? cursor : undefined);
    if (direction.kind === "need-direction") {
      log("info", lang === "zh-CN"
        ? "移动：先移动鼠标预览方向，再输入距离。也可输入目标坐标。"
        : "Move: point in the intended direction before typing a distance, or enter the target coordinates.");
      return;
    }
    if (direction.kind === "aimed") cursor = direction.cursor;
  }
  const outcome = applyInteractiveTextInput(session, raw, cursor, activeLayerRef.current, allMeshesNow(), units);
  if (scope && outcome.status === "continue") sketchMoveDirection.continue(session, outcome.session, scope);
  applyInteractiveOutcome(outcome);
    },
    [allMeshesNow, applyInteractiveOutcome, getSketchMoveScope, lang, log, sketchMoveDirection, exactTransformText, viewportElevatorRef],
  );

  const handleInteractiveOptionClick = useCallback(
    (key: string) => {
  const session = interactiveSessionRef.current;
  if (!session) return;
  const actualKey =
    Object.keys(session.options).find((k) => k.toLowerCase() === key.toLowerCase()) ?? key;
  const current = session.options[actualKey];
  let raw = actualKey;
  if (current && /^(yes|no)$/i.test(current)) {
    raw = `${actualKey}=${/^yes$/i.test(current) ? "No" : "Yes"}`;
  } else if (
    actualKey.toLowerCase() === "center" ||
    actualKey.toLowerCase() === "centre"
  ) {
    raw = "c";
  }
  if(session.exactCurveConstruction){session.exactCurveConstruction.text(raw,hoverPointRef.current??undefined);return;}
  if(session.exactDocumentText?.(raw))return;
  if(session.viewportPointFrame){exactTransformText?.(raw,hoverPointRef.current);return;}
  applyInteractiveOutcome(
    applyInteractiveTextInput(
      session,
      raw,
      hoverPointRef.current,
      activeLayerRef.current,
      allMeshesNow(),
    ),
  );
    },
    [allMeshesNow, applyInteractiveOutcome, exactTransformText],
  );

  useEffect(() => installSketchCopyToggle({
    profile: viewportInteractionProfile,
    session: () => interactiveSessionRef.current,
    onToggle: () => handleInteractiveOptionClick("Copy"),
  }), [handleInteractiveOptionClick, interactiveSessionRef]);

  return { handleInteractiveHover, handleInteractiveText, handleInteractiveOptionClick };
}
