import { defaultArchProps } from "../../../rhino/arch";
import type { EvaluationResult, SubObjectSelection, TriMeshData, CurveData, InteractiveSessionState, ArchObjectProps } from "../../../types/blueprint";
import type { SubDChainSession } from "../../subdChainSession";
import type { SubDRegionSession } from "../../subdRegionSession";
import type { GuardedEdgePick } from "../../rhino/moveSubDGuarded";
import type { ParsedCommand } from "../../../rhino/commands";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import type { LayerState, DocSnapshot } from "../../types";

export interface RunBoxBatchCommandPorts {
  resultRef: React.MutableRefObject<EvaluationResult | null>;
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  chainRef: React.MutableRefObject<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  sceneCurvesRef: { readonly current: CurveData[]; };
  deletedMeshIdsRef: { readonly current: string[]; };
  layersRef: React.MutableRefObject<LayerState[]>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  archPropsMapRef: React.MutableRefObject<Record<string, ArchObjectProps>>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  lastCreatedIdsRef: React.MutableRefObject<string[]>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
}

export async function runBoxBatchCommand(ports: RunBoxBatchCommandPorts, raw: string, manual: boolean) {
  const {
    resultRef, nativeSubDSelectionRef, chainRef, subDPostSelectRef, groupEditCtxRef, documentStore,
    sceneMeshesRef, sceneCurvesRef, deletedMeshIdsRef, layersRef, activeLayerRef,
    interactiveSessionRef, archPropsMapRef, subObjectRef, lastCreatedIdsRef, log, commit,
  } = ports;
    if (!manual || /[;\r\n]/.test(raw)) {
      log("error", "BoxBatch: enter one standalone line in the command bar.");
      return;
    }
    const session=documentStore.session, revision=documentStore.revision, layer=activeLayerRef.current;
    const valid=()=>{
      const target=layersRef.current.find(l=>l.name===layer);
      return target && !target.layerHidden && !target.layerLocked && activeLayerRef.current===layer &&
        session===documentStore.session && revision===documentStore.revision &&
        !groupEditCtxRef.current && !interactiveSessionRef.current && !subObjectRef.current &&
        !nativeSubDSelectionRef.current.length && !chainRef.current && !subDPostSelectRef.current;
    };
    try {
      const {stageBoxBatch,boxBatchHelp}=await import("../../boxBatch");
      if(!valid()){log("error","BoxBatch: check document changes, active edits and layer access.");return;}
      const old=sceneMeshesRef.current, previews=resultRef.current?.meshes ?? [];
      const taken=new Set([...old,...previews,...sceneCurvesRef.current].map(o=>o.id ?? ""));
      for(const id of [...deletedMeshIdsRef.current,...Object.keys(archPropsMapRef.current)]) taken.add(id);
      const meshes=stageBoxBatch(raw,layer,taken,[...old,...previews].map(m=>m.name));
      if(!meshes){log("error","BoxBatch: check unique names and increasing integer bounds. "+boxBatchHelp);return;}
      const archPropsMap={...archPropsMapRef.current};
      for(const m of meshes) archPropsMap[m.id]=defaultArchProps(m);
      const ids=meshes.map(m=>m.id);
      if(!valid()){log("error","BoxBatch: document changed.");return;}
      commit({sceneMeshes:[...old,...meshes],archPropsMap,selectedMeshIds:ids,selectedCurveIds:[]});
      lastCreatedIdsRef.current=ids;
      log("result",`BoxBatch: added ${ids.length} boxes. Undo once to remove this batch.`);
    } catch {log("error","BoxBatch: unable to build the batch.");}
    return;

}
