import type { CommandLog } from "./commandContracts";
import { viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { rhinoFaceEditOwner } from "../../rhino/faceEditOwner";
import type { RhinoOptionsState,SubObjectSelection } from "../../../types/blueprint";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";

interface AdmitLegacyFaceRoutePorts {
  exactStepIssue: "STEP export does not preserve exact solids. Use Save to preserve the B-Rep.";
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  log: CommandLog;
}
export interface AdmitLegacyFaceRouteInput {
  name: string;
}

export function admitLegacyFaceRoute(ports: AdmitLegacyFaceRoutePorts, input: AdmitLegacyFaceRouteInput) {
  const {
    exactStepIssue, rhinoOptionsRef, exactRegistry, subObjectRef, log,
  } = ports;
  const { name } = input;
  const faceRegistry = exactRegistry.current;
  const rhinoPushPull = name === "PushPull" && viewportInteractionProfile() === "rhino";
  const faceRoute = rhinoPushPull ? rhinoFaceEditOwner(subObjectRef.current, faceRegistry) : undefined;
  const ordinaryMixedPushPull = faceRoute === "ordinary" && faceRegistry?.scope === "mixed";
  if (faceRoute === "no-face" && faceRegistry?.projectBodies().canonicalBodies?.length) {
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    log("info", zh ? "PushPull：请先用 Ctrl+Shift 选中可见、未锁定的面。" :
      "PushPull: Ctrl+Shift-click a visible, unlocked face first.");
    return;
  }
  if (faceRoute === "canonical") {
    log("info", "Legacy exact solids are read-only. Use PushPull in a v2 exact document.");
    return;
  }
  if (!ordinaryMixedPushPull && !(name==="SelName" && faceRegistry?.scope==="mixed") && exactRegistry.current && !/^(Undo|Redo|Save|SaveAs|Open|What|Volume|Area|Top|Front|Right|CPlaneWorldFront|Perspective|ZoomExtents|Zoom|SelAll|SelNone|Lock|Unlock|UnlockAll|Hide|Show|ExportSKP)$/i.test(name)) {
    log("error", name === "ExportSTEP" ? exactStepIssue : "Exact solids: use ExactResize on a picked face; mesh commands disabled.");
    return;
  }
  return true;
}
