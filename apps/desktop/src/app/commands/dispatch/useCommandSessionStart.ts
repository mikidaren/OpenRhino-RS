import type { PendingPrimitiveSubmit } from "./commandContracts";
import { useCallback } from "react";
import { SUPER_LINE } from "../../../rhino/sketchSuperLine";
import { viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { startInteractiveSession } from "../../../rhino/interactive";
import { parsePolarAxis } from "../../../rhino/polarAxis";
import type { CurveData,InteractiveSessionState,ViewportLayout,CameraPreset } from "../../../types/blueprint";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import type { ActivePromptState } from "../../../components/CommandBar";
import type { Pt } from "../../types";
import {effectiveCPlaneForPane,type CPlaneState} from "../../../viewport/cplane";
import type {DimensionStyle} from "../../../viewport/dimensionStyle";

interface UseCommandSessionStartPorts {
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  setActivePrompt: React.Dispatch<React.SetStateAction<(ActivePromptState & { surfaceDrawing?: { session: InteractiveSessionState; rim: Pt[]; height(point: Pt): number; current(): boolean; pick(point: Pt): void; } | undefined; }) | null>>;
  setLastCommand: React.Dispatch<React.SetStateAction<string | null>>;
  setInteractiveSession: React.Dispatch<React.SetStateAction<InteractiveSessionState | null>>;
  setHoverPoint: React.Dispatch<React.SetStateAction<Pt>>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  hoverPointRef: React.MutableRefObject<Pt>;
  viewportLayoutRef: React.MutableRefObject<ViewportLayout>;
  cameraPresetRef: React.MutableRefObject<CameraPreset>;
  cplaneRef: React.MutableRefObject<CPlaneState>;
  readPane?:()=>CameraPreset;
  readDimensionStyle?:()=>DimensionStyle|undefined;
  log: (kind: "error" | "command" | "info" | "result", text: string, warnings?: readonly string[] | undefined) => void;
  submitExactPick: React.MutableRefObject<PendingPrimitiveSubmit | null>;
}

export function useCommandSessionStart(ports: UseCommandSessionStartPorts) {
  const {
    documentStore, setActivePrompt, setLastCommand, setInteractiveSession, setHoverPoint,
    activeLayerRef, interactiveSessionRef, hoverPointRef, viewportLayoutRef, cameraPresetRef,
    cplaneRef, log, submitExactPick,
  } = ports;
  const beginInteractiveSession = useCallback(
    (
  commandName: string,
  options: Record<string, string>,
  targetIds: string[],
  sourceCurve?: CurveData | null,
  componentTransform?: InteractiveSessionState["componentTransform"],
  facePlane?: InteractiveSessionState["facePlane"],
  allowSketchCircleFace = false,
  useRhinoRectanglePlaneDefault = false,
  ownsExactPrimitive?:()=>boolean,
    ) => {
  if (!ownsExactPrimitive) submitExactPick.current=null;
  const dimension=["Dim","DimAligned","DimContinue"].includes(commandName),pane=ports.readPane?.()??cameraPresetRef.current;
  const drawingPlane = dimension?effectiveCPlaneForPane(cplaneRef.current,pane):ownsExactPrimitive || commandName==="ArcCenter" ||
    (cameraPresetRef.current === "perspective" && viewportLayoutRef.current === "single")
    ? cplaneRef.current : undefined;
  const session = startInteractiveSession(commandName, options, targetIds, sourceCurve ?? null, facePlane, drawingPlane,
    commandName==="Line" && viewportInteractionProfile()==="sketchup",ownsExactPrimitive);
  if(dimension)session.dimensionStyle=ports.readDimensionStyle?.();
  if (useRhinoRectanglePlaneDefault && commandName === "Rectangle" && session.rectanglePlane &&
      viewportInteractionProfile() === "rhino") {
    // A bare picker inherited Center=0,0,0 from the catalog, not from the user.
    session.options.Center = "No";
    session.rhinoRectanglePlaneDefault = true;
  }
  if (commandName === "Scale" && viewportInteractionProfile() === "sketchup") session.scaleLengthMode = "factor";
  if (commandName === "Rectangle" && viewportInteractionProfile() === "sketchup") {
    session.sketchRectangleFace = {session:documentStore.session, revision:documentStore.revision, layer:activeLayerRef.current};
  }
  if (allowSketchCircleFace && commandName === "Circle" && viewportInteractionProfile() === "sketchup") {
    session.sketchCircleFace = {session:documentStore.session, revision:documentStore.revision, layer:activeLayerRef.current};
  }
  if (componentTransform) session.componentTransform = componentTransform;
  if (commandName==="ArrayPolar" && options.Axis==="CPlane") session.polarNormal=parsePolarAxis({Axis:"CPlane"},cplaneRef.current).normal;
  // Never inherit the previous command's hover direction on an elevated floor.
  if (session.commandName === "ExtrudeCrv" && session.pickConstraint.kind === "height") {
    hoverPointRef.current = [...session.pickConstraint.basePoint];
    setHoverPoint(hoverPointRef.current);
  }
  interactiveSessionRef.current = session;
  setInteractiveSession(session);
  setActivePrompt(null);
  setLastCommand(session.commandName);
  log("command", session.sketchPencil ? SUPER_LINE : commandName);
  log("info", session.prompt);
  return session;
    },
    [log],
  );

  return { beginInteractiveSession };
}
