import { captureMeshTargets } from "../../rhino/meshTargets";
import { formatMeasurement } from "../../../core/measurement";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { SubObjectKind, SubObjectSelection, RhinoOptionsState, TriMeshData, ArchObjectProps } from "../../../types/blueprint";
import type { SubDChainSession } from "../../subdChainSession";
import type { SubDRegionSession } from "../../subdRegionSession";
import type { GuardedEdgePick } from "../../rhino/moveSubDGuarded";
import type { ParsedCommand } from "../../../rhino/commands";
import type { SubDCage } from "../../../core/geometry/subdKey";
import type { DocSnapshot, LayerState } from "../../types";
import type { AppLanguage } from "../../../i18n/index";
import type { ObjectGroup, BlockInstance } from "../../appHelpers";

export interface GuardedSubdPorts {
  setSubDPostSelectKind: React.Dispatch<React.SetStateAction<SubObjectKind | null>>;
  chainRef: React.MutableRefObject<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>;
  subDPostSelectRef: React.MutableRefObject<ParsedCommand | null>;
  syncNativeSubDSelection: (items: SubObjectSelection[]) => void;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
  lang: AppLanguage;
  liveChainCage: (id: string) => SubDCage | undefined;
}
export interface GuardedSubdInput {
  parsed: ParsedCommand;
  name: string;
  readMeshScope: () => { session: {}; revision: number; selectedMeshIds: string[]; sceneMeshes: TriMeshData[]; layers: LayerState[]; activeLayer: string; archPropsMap: Record<string, ArchObjectProps>; mixed: boolean; blocked: Set<string>; groups: ObjectGroup[]; instances: BlockInstance[]; history: Map<string, string>; previews: TriMeshData[]; };
}

export function routeGuardedSubd(ports: GuardedSubdPorts, input: GuardedSubdInput): CommandRouteResult {
  const {
    setSubDPostSelectKind, chainRef, subDPostSelectRef, syncNativeSubDSelection, rhinoOptionsRef,
    sceneMeshesRef, selectedMeshIdsRef, subdCagesRef, log, commit, lang, liveChainCage,
  } = ports;
  const { parsed, name, readMeshScope } = input;
  if (name==="CheckSubDCurtain") return (async () => {
    const zh=lang==="zh-CN";
    const request=selectedMeshIdsRef.current.length===2 ? captureMeshTargets(readMeshScope()) : null;
    const cages=subdCagesRef.current;
    if (!request || parsed.rawArgs.trim() || request.picked.some(m=>!liveChainCage(m.id))) {
      log("error",zh ? "CheckSubDCurtain：仅选一个独立 SubD 屋面和一片开链 Panels 幕墙，无需参数。" : parsed.spec.prompt);
      return;
    }
    try {
      const {checkSubDCurtain,panelRanges}=await import("../../rhino/checkSubDCurtain");
      if (!request.matches(readMeshScope()) || cages!==subdCagesRef.current)
        throw Error(zh?"场景或选择已改变，请重新选择。":"Document or selection changed. Select again.");
      const {count,max,panels}=checkSubDCurtain(request.picked.map(mesh=>({mesh,cage:cages.get(mesh.id)!})),zh);
      const gap=formatMeasurement(max,1,rhinoOptionsRef.current.units);
      const list=panels.length ? (zh?"，面板编号 ":"; panel #")+panelRanges(panels) : "";
      log("result","CheckSubDCurtain: "+(zh
        ? `墙头最大高差 ${gap}，超差 ${panels.length}/${count}${list}。按墙头顺序从 1 起，阈值 1e-8 m。只读，未关联。`
        : `max head height difference ${gap}; ${panels.length}/${count} over 1e-8 m${list}. Numbered from 1 along the head. Read only, no link.`));
    } catch(error) {
      log("error","CheckSubDCurtain: "+(error instanceof Error ? error.message : String(error)));
    }
    return;
  })();
  if (name==="MoveSubDGuarded") return (async () => {
    const zh=lang==="zh-CN", units=rhinoOptionsRef.current.units;
    const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
    const source=request?.picked[0], cage=source && liveChainCage(source.id);
    if (!request || !source || !cage || subDPostSelectRef.current) {
      log("error",zh ? "MoveSubDGuarded：只选一个独立 SubD 整体。输入 MoveSubDGuarded Delta=0,0,450mm，再点移边和保护边。" : parsed.spec.prompt);
      return;
    }
    try {
      const picking=!/\b(?:edge|protect)\s*=/i.test(parsed.rawArgs);
      const {moveSubDGuarded,GuardedEdgePick}=await import("../../rhino/moveSubDGuarded");
      const apply=(raw:string)=>{
        if (!request.matches(readMeshScope()) || cage!==liveChainCage(source.id) || units!==rhinoOptionsRef.current.units)
          throw Error(zh ? "场景或选择已改变，请重新选择。" : "Document or selection changed. Select again.");
        const {next,max,tolerance,samples}=moveSubDGuarded(raw,cage,source,units,zh);
        if (next) {
          const cages=new Map(subdCagesRef.current);
          cages.set(source.id,next.cage);
          commit({sceneMeshes:sceneMeshesRef.current.map(m=>m===source ? next.mesh : m),subdCages:[...cages]});
        }
        const d=formatMeasurement(max,1,units), limit=formatMeasurement(tolerance,1,units);
        const status=next ? (zh?"已移动":"moved") : max>tolerance ? (zh?"超差，未移动":"over tolerance, not moved") : (zh?"仅检查，未移动":"check only, not moved");
        log(next ? "result" : "info","MoveSubDGuarded: "+status+(zh
          ? `。保护边 ${samples} 个显示样点，最大偏差 ${d}，容差 ${limit}。原幕墙和分缝为独立快照，不自动更新。`
          : `. ${samples} display samples, max drift ${d}, tolerance ${limit}. Existing curtain and seam snapshots do not update.`));
      };
      if (!picking) apply(parsed.rawArgs);
      else {
        if (chainRef.current || subDPostSelectRef.current || !request.matches(readMeshScope()) ||
            cage!==liveChainCage(source.id) || units!==rhinoOptionsRef.current.units)
          throw Error(zh?"场景或选择已改变，请重新选择。":"Document or selection changed. Select again.");
        const session=new GuardedEdgePick(source.id,cage,parsed.rawArgs,units,zh,apply);
        chainRef.current=session;
        syncNativeSubDSelection(session.items);
        setSubDPostSelectKind("edge");
        log("info", session.prompt);
      }
    } catch(error) {
      log("error","MoveSubDGuarded: "+(error instanceof Error ? error.message : String(error)));
    }
    return;
  })();
  return NEXT_COMMAND;
}
