import type { LegacyCommandSnapshot } from "./commandOwnership";
import { stageExactDelete } from "../../rhino/exactDelete";
import { findOptString } from "../../sceneHelpers";
import { dxfExportIssue } from "../../dxfScope";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { PhysicalEdgePick } from "../../../viewport/marqueeSelect";
import type { SubDChainSession } from "../../subdChainSession";
import type { SubDRegionSession } from "../../subdRegionSession";
import type { GuardedEdgePick } from "../../rhino/moveSubDGuarded";
import type { ParsedCommand } from "../../../rhino/commands";
import type { DocumentStore } from "../../documentStore";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { CurveData, TriMeshData, ArchObjectProps } from "../../../types/blueprint";
import type { PendingExplicitEdit } from "./commandOwnership";
import type { DocSnapshot, LayerState } from "../../types";
import type { ObjectGroup, BlockInstance } from "../../appHelpers";

export interface CanonicalDeletePorts {
  selectedNodeId: string | null;
  physicalEdgeRef: React.MutableRefObject<readonly PhysicalEdgePick[]>;
  chainRef: React.MutableRefObject<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  pendingExplicitEdits: React.MutableRefObject<Set<PendingExplicitEdit>>;
  blueprintFocusRef: React.MutableRefObject<boolean>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  exactEditSubmitting: () => boolean;
  exactPreviewCancel: () => boolean;
}
export interface CanonicalDeleteInput {
  ownsAiSession: (() => boolean) | undefined;
  pending: PendingExplicitEdit | undefined;
  parsed: ParsedCommand;
  name: string;
  pendingEditCurrent: () => boolean;
  readMeshScope: () => { session: {}; revision: number; selectedMeshIds: string[]; sceneMeshes: TriMeshData[]; layers: LayerState[]; activeLayer: string; archPropsMap: Record<string, ArchObjectProps>; mixed: boolean; blocked: Set<string>; groups: ObjectGroup[]; instances: BlockInstance[]; history: Map<string, string>; previews: TriMeshData[]; };
}

export function routeCanonicalDelete(ports: CanonicalDeletePorts, input: CanonicalDeleteInput): CommandRouteResult {
  const {
    selectedNodeId, physicalEdgeRef, chainRef, subDPostSelectRef, documentStore, exactRegistry,
    sceneCurvesRef, selectedMeshIdsRef, pendingExplicitEdits, blueprintFocusRef, log, commit,
    exactEditSubmitting, exactPreviewCancel,
  } = ports;
  const { ownsAiSession, pending, parsed, name, pendingEditCurrent, readMeshScope } = input;
  if (exactRegistry.current && name==="Delete") {
    const registry=exactRegistry.current;
    const blocked=()=>!pendingEditCurrent() || ownsAiSession?.()===false || exactEditSubmitting() ||
      [...pendingExplicitEdits.current].some(job=>job!==pending&&!job.cancelled&&job.session===documentStore.session);
    if (registry.scope==="mixed" && blocked()) {
      log("info","Delete: wait for the pending exact edit to finish.");
      return;
    }
    const scope=readMeshScope();
    const patch=stageExactDelete(registry,{
      ...scope,mixed:scope.mixed || !!((registry.scope!=="mixed" && sceneCurvesRef.current.length) ||
        physicalEdgeRef.current.length || chainRef.current || subDPostSelectRef.current ||
        (blueprintFocusRef.current && selectedNodeId)),
    });
    if (!patch) {
      log("error",registry.scope==="mixed" ? "Delete: select one visible, unlocked whole exact solid only." :
        "Delete: select visible, unlocked whole exact solids only.");
      return;
    }
    if (registry.scope==="mixed") {
      exactPreviewCancel();
      if (blocked() || documentStore.session!==scope.session || documentStore.revision!==scope.revision ||
          exactRegistry.current!==registry || selectedMeshIdsRef.current!==scope.selectedMeshIds) return;
    }
    if (commit(patch)) log("result","Delete: removed "+scope.selectedMeshIds.length+" exact solid(s). Undo restores them.");
    return;
  }
  if (name === "ExportCAD" || name === "ExportDXF") {
    const issue = dxfExportIssue(!!exactRegistry.current);
    if (issue) { log("error", issue); return; }
  }
  /* Wave SKP-4: SketchUp export writes triangle meshes, so exact solids
     refuse unless the caller opted into TessellateExact. (`options` is
     only bound later in this handler, hence parsed.options here.) */
  if (name === "ExportSKP" && exactRegistry.current &&
      !/^(yes|true|1|on)$/i.test((findOptString(parsed.options, ["TessellateExact"]) ?? "").trim())) {
    log("error", "ExportSKP: exact B-Rep solids require TessellateExact=Yes before exporting to SketchUp triangle meshes.");
    return;
  }
  return NEXT_COMMAND;
}
