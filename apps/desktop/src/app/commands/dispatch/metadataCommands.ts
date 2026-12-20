import type { LegacyCommandSnapshot } from "./commandOwnership";
import { workspaceMetadataCommand } from "../../workspaceMetadataGate";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { ObjectGroup } from "../../appHelpers";
import type { DocumentStore } from "../../documentStore";
import type { RhinoOptionsState, CurveData, TriMeshData } from "../../../types/blueprint";
import type { LayerState, DocSnapshot } from "../../types";
import type { LayerIsolationState } from "../../../cad/layerIsolation";
import type { AppLanguage } from "../../../i18n/index";

export interface MetadataPorts {
  setGroups: React.Dispatch<React.SetStateAction<ObjectGroup[]>>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  hiddenMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  layersRef: React.MutableRefObject<LayerState[]>;
  groupsRef: React.MutableRefObject<ObjectGroup[]>;
  layerIsolationRef: React.MutableRefObject<LayerIsolationState | null>;
  isolateRestoreRef: React.MutableRefObject<{ hiddenMeshes: string[]; hiddenCurves: string[]; } | null>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  pushHistory: () => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  refuseRectangleLegacyEdit: (command: string, ids: readonly string[]) => boolean;
  lang: AppLanguage;
  allMeshesNow: () => TriMeshData[];
}
export interface MetadataInput {
  ownsAiSession: (() => boolean) | undefined;
  name: string;
  pendingEditCurrent: () => boolean;
  options: Record<string, string>;
  visibleMeshes: () => TriMeshData[];
  visibleCurves: () => CurveData[];
  applySelection: (meshIds: string[], curveIds: string[], label: string) => void;
}

export function routeMetadata(ports: MetadataPorts, input: MetadataInput): CommandRouteResult {
  const {
    setGroups, documentStore, rhinoOptionsRef, hiddenMeshIdsRef, hiddenCurveIdsRef, sceneCurvesRef,
    lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef, layersRef, groupsRef,
    layerIsolationRef, isolateRestoreRef, log, pushHistory, commit, refuseRectangleLegacyEdit, lang,
    allMeshesNow,
  } = ports;
  const { ownsAiSession, name, pendingEditCurrent, options, visibleMeshes, visibleCurves, applySelection } = input;
  const metadata = workspaceMetadataCommand(name);
  if (metadata) return (async () => {
    const {session, revision} = documentStore;
    const meshSelection = selectedMeshIdsRef.current, curveSelection = selectedCurveIdsRef.current;
    const mod = await import("../workspaceMetadataCommands");
    if (session !== documentStore.session || revision !== documentStore.revision ||
        meshSelection !== selectedMeshIdsRef.current || curveSelection !== selectedCurveIdsRef.current ||
        !pendingEditCurrent() || ownsAiSession?.() === false) return;
    if (metadata === "visibility") {
      mod.applyVisibilityCommand(name, {
        snapshot: () => ({session, lang: rhinoOptionsRef.current.appearance.language,
          selectedMeshIds: meshSelection, selectedCurveIds: curveSelection, layers: layersRef.current,
          hiddenMeshIds: hiddenMeshIdsRef.current, hiddenCurveIds: hiddenCurveIdsRef.current,
          lockedMeshIds: lockedMeshIdsRef.current, lockedCurveIds: lockedCurveIdsRef.current,
          layerIsolation: layerIsolationRef.current}),
        isolateRestore: isolateRestoreRef, meshes: allMeshesNow, curves: () => sceneCurvesRef.current, commit, log,
      });
    } else {
      mod.applyGroupCommand(name, options, {groups: groupsRef.current, meshSelection, curveSelection,
        lang, visibleMeshes, visibleCurves, applySelection, refuseRectangleLegacyEdit, log,
        setGroupsLive: next => {pushHistory(); groupsRef.current = next; setGroups(next);}});
    }
    return;
  })();
  return NEXT_COMMAND;
}
