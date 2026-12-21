import type { CommandLog } from "./commandContracts";
import type { LayoutSheet } from "../../../viewport/drafting";
import { approveStandaloneNewV2,type createProjectReplace } from "../../projectPersistence";
import { WORLD_TOP_CPLANE } from "../../../viewport/cplane";
import { EMPTY_GRAPH,workspaceTemplateLayers } from "../../constants";
import { viewportInteractionProfile } from "../../../rhino/interactionPreference";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import type { RhinoOptionsState,InteractiveSessionState } from "../../../types/blueprint";
import type { createExactAppSessionV2 } from "../../exactAppSessionV2";
import type { createExactLineStartGateV2 } from "../../exactLineAppToolV2";
import type { useExactSolidPreviewV2 } from "../../useExactSolidPreviewV2";

export interface RunNewDocumentCommandPorts {
  skpAbortRef: React.MutableRefObject<AbortController | null>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  blankLayoutSheet: LayoutSheet;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  coldIntent: React.MutableRefObject<{ stopped: boolean; }>;
  log: CommandLog;
  exactV2: ReturnType<typeof createExactAppSessionV2>;
  primitiveGate: ReturnType<typeof createExactLineStartGateV2>;
  solidTool: ReturnType<typeof useExactSolidPreviewV2>;
  cancelLoft: () => void;
  cancelRevolve: () => void;
  cancelKnife: () => void;
  cancelMatch: () => void;
  refuseRustReplacement: () => boolean;
  beginOpen: () => { current: () => boolean; unchanged: () => boolean; };
  hasProjectWork: () => boolean;
  applyTomo3DProject: ReturnType<typeof createProjectReplace>;
}

export async function runNewDocumentCommand(ports: RunNewDocumentCommandPorts, segments: readonly string[]) {
  const {
    skpAbortRef, documentStore, rhinoOptionsRef, blankLayoutSheet, interactiveSessionRef, coldIntent,
    log, exactV2, primitiveGate, solidTool, cancelLoft, cancelRevolve, cancelKnife, cancelMatch,
    refuseRustReplacement, beginOpen, hasProjectWork, applyTomo3DProject,
  } = ports;
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (segments.length !== 1 || /\s/.test(segments[0]!)) {
      log("error", zh ? "请单独执行 New，不带参数。" : "Run New on its own, without arguments.");
      return;
    }
    const owner=exactV2.active(),view=documentStore.getKernelReadProjectionV2();
    const canDiscard=()=>!!owner && exactV2.active()===owner && view===documentStore.getKernelReadProjectionV2()
      && owner.controller.canSave() && !interactiveSessionRef.current && !solidTool.panel;
    const discardable=!!view && exactV2.locked() && canDiscard();
    if (!approveStandaloneNewV2(()=>!discardable && refuseRustReplacement(),()=>discardable || hasProjectWork(),
      ()=>window.confirm(zh ? "新建空白工程？当前工程将关闭，未保存的修改会丢失。"
        : "Start a blank project? The current project will close, and unsaved changes will be lost."),
      ()=>!!interactiveSessionRef.current,primitiveGate.reset)) return;
    if (discardable && !canDiscard()) return;
    const ticket = beginOpen();
    const confirmedNew = discardable ? {view,current:()=>canDiscard()&&ticket.unchanged()} : undefined;
    coldIntent.current = { stopped: false };
    cancelKnife(); cancelLoft(); cancelMatch(); cancelRevolve();
    skpAbortRef.current?.abort();
    log("command", "New");
    await applyTomo3DProject(ticket,{kind:"legacy",project:{
      schemaVersion: 2, app: "TOMO3D", savedAt: "", name: "Untitled",
      meshes: [], curves: [], layers: workspaceTemplateLayers(viewportInteractionProfile()), activeLayer: "Default", blueprint: EMPTY_GRAPH,
      cplane: WORLD_TOP_CPLANE, displayMode: "shaded", layoutSheet: blankLayoutSheet,
    }},undefined,true,undefined,confirmedNew);
    if (confirmedNew) exactV2.dropStale();
    return;

}
