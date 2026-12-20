import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { SubObjectKind, SubObjectSelection, InteractiveSessionState } from "../../../types/blueprint";
import type { SubDChainSession } from "../../subdChainSession";
import type { SubDRegionSession } from "../../subdRegionSession";
import type { GuardedEdgePick } from "../../rhino/moveSubDGuarded";
import type { ParsedCommand } from "../../../rhino/commands";
import type { SubDCage } from "../../../core/geometry/subdKey";

export interface SelectComponentsPorts {
  setSubDPostSelectKind: React.Dispatch<React.SetStateAction<SubObjectKind | null>>;
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  chainRef: React.MutableRefObject<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  syncNativeSubDSelection: (items: SubObjectSelection[]) => void;
  interactiveSession: InteractiveSessionState | null;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  liveChainCage: (id: string) => SubDCage | undefined;
  beginEdgeFilter: (ids: string[], raw: string) => Promise<void>;
}
export interface SelectComponentsInput {
  parsed: ParsedCommand;
  name: string;
  pendingKind: SubObjectKind | null;
}

export function routeSelectComponents(ports: SelectComponentsPorts, input: SelectComponentsInput): CommandRouteResult {
  const {
    setSubDPostSelectKind, nativeSubDSelectionRef, chainRef, subDPostSelectRef,
    syncNativeSubDSelection, interactiveSession, selectedMeshIdsRef, selectedCurveIdsRef, subObjectRef,
    subdCagesRef, log, liveChainCage, beginEdgeFilter,
  } = ports;
  const { parsed, name, pendingKind } = input;
  if (name==="SelSubDEdges") {
    if (subDPostSelectRef.current || interactiveSession || selectedCurveIdsRef.current.length) {
      log("info","SelSubDEdges: finish other tools and preselect only SubDs."); return;
    }
    beginEdgeFilter(selectedMeshIdsRef.current,parsed.rawArgs);
    return;
  }
  if (name==="InvertSubObjects") return (async () => {
    if (subDPostSelectRef.current || interactiveSession || subObjectRef.current) {
      log("info",name+": finish other tools and select only authored SubD components."); return;
    }
    const { invertSubObjects } = await import("../../invertSubObjects");
    const inverted = invertSubObjects(nativeSubDSelectionRef.current,liveChainCage);
    if (typeof inverted === "string") { log("info",name+": "+inverted); return; }
    syncNativeSubDSelection(inverted);
    log("result",name+": "+inverted.length+" SubD component(s) selected.");
    return;
  })();
  if (name==="SelFacesToBoundary") return (async () => {
    if (subDPostSelectRef.current && pendingKind!=="face") {
      log("info","Finish the current component selection first."); return;
    }
    const { SubDRegionSession } = await import("../../subdRegionSession");
    const region=SubDRegionSession.start(nativeSubDSelectionRef.current,liveChainCage);
    if (typeof region==="string") { log("info",name+": "+region); return; }
    chainRef.current=region;
    setSubDPostSelectKind("face");
    log("info",name+": pick faces inside regions to add. Enter accepts; Esc restores the boundary.");
    return;
  })();
  if (name==="SelEdgeLoop" || name==="SelEdgeRing" || name==="SelFaceLoop") return (async () => {
    const mode = name==="SelFaceLoop" ? "face" : name==="SelEdgeLoop" ? "loop" : "ring";
    if (subDPostSelectRef.current && pendingKind!==(mode==="face" ? "face" : "edge")) {
      log("info","Finish the current component selection first."); return;
    }
    if (![...subdCagesRef.current.keys()].some(liveChainCage)) {
      log("info",name + ": no visible unlocked SubD control cage."); return;
    }
    const { SubDChainSession } = await import("../../subdChainSession");
    chainRef.current = new SubDChainSession(mode,
      nativeSubDSelectionRef.current,subdCagesRef.current);
    setSubDPostSelectKind("edge");
    const target = mode==="face" ? "an edge between two SubD quads" : "SubD edges";
    log("info",name + ": pick "+target+". Ctrl-click a bright seed to remove its group. Enter accepts; Esc cancels.");
    return;
  })();
  return NEXT_COMMAND;
}
