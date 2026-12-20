import { captureMeshTargets } from "../../rhino/meshTargets";
import { uid } from "../../sceneHelpers";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { RhinoOptionsState, TriMeshData, ArchObjectProps } from "../../../types/blueprint";
import type { ParsedCommand } from "../../../rhino/commands";
import type { DocSnapshot, LayerState } from "../../types";
import type { ObjectGroup, BlockInstance } from "../../appHelpers";

export interface CutMeshesPorts {
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  coldIntent: React.MutableRefObject<{ stopped: boolean; }>;
  lastNonEnterCommandRef: React.MutableRefObject<ParsedCommand | null>;
  lastCreatedIdsRef: React.MutableRefObject<string[]>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  commit: (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
}
export interface CutMeshesInput {
  parsed: ParsedCommand;
  name: string;
  readMeshScope: () => { session: {}; revision: number; selectedMeshIds: string[]; sceneMeshes: TriMeshData[]; layers: LayerState[]; activeLayer: string; archPropsMap: Record<string, ArchObjectProps>; mixed: boolean; blocked: Set<string>; groups: ObjectGroup[]; instances: BlockInstance[]; history: Map<string, string>; previews: TriMeshData[]; };
}

export function routeCutMeshes(ports: CutMeshesPorts, input: CutMeshesInput): CommandRouteResult {
  const {
    rhinoOptionsRef, selectedMeshIdsRef, coldIntent, lastNonEnterCommandRef, lastCreatedIdsRef, log,
    commit,
  } = ports;
  const { parsed, name, readMeshScope } = input;
  if (name==="Cap") return (async () => {
    const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
    const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
    if (!request || parsed.rawArgs.trim()) {
      log("error",zh ? "Cap：请只选一个未锁定、可见且无关联的独立网格，不带参数；不会自动拼接分开的面。" :
        "Cap: preselect one visible, unlocked standalone mesh. No arguments. Cap does not join separate walls.");
      return;
    }
    try {
      const {stageCapWithTranslatedFallback}=await import("../../rhino/capAxis");
      const live=readMeshScope();
      if (!request.matches(live)) throw Error("Document changed. Select again.");
      const source=request.picked[0];
      const {mesh:capped,openings,family}=stageCapWithTranslatedFallback(source);
      if (!commit({sceneMeshes:live.sceneMeshes.map(m=>m===source ? capped : m)})) return;
      log("result",family==="translated"
        ? (zh ? "Cap：已封闭同一直拉壳的两个平移匹配平面端口，网格通过闭壳检查。"
          : "Cap: filled two exactly translated planar ends. Closed mesh topology verified.")
        : openings===2
        ? (zh ? "Cap：已封闭直拉壳两端匹配的轴对齐平面开口，网格通过闭壳检查。"
          : "Cap: closed two matching axis-plane ends of one straight shell. Closed mesh topology verified.")
        : (zh ? "Cap：已封闭一个轴对齐的凸形或正交 L 形开口，网格通过闭壳检查。"
          : "Cap: filled one convex or orthogonal L-shaped axis-plane opening. Closed mesh topology verified."));
    } catch(error) {
      log("error","Cap: "+(error instanceof Error ? error.message : String(error)));
    }
    return;
  })();
  if (name==="Trim") return (async () => {
    const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
    const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
    if (!request) {
      log("error",zh ? "Trim：请选择一个独立网格；暂不支持修剪曲线。未修改模型。"
        : "Trim: select one editable standalone mesh. Curve trimming is not supported. No geometry changed.");
      return;
    }
    const intent=coldIntent.current;
    try {
      const units=rhinoOptionsRef.current.units;
      const {trimMesh,trimPlane}=await import("../../rhino/splitMesh");
      if (coldIntent.current!==intent || intent.stopped) return;
      const plane=trimPlane(parsed.rawArgs,units);
      const live=readMeshScope();
      if (!request.matches(live) || units!==rhinoOptionsRef.current.units || lastNonEnterCommandRef.current!==parsed)
        throw Error("Document or selection changed. Select again.");
      const source=request.picked[0]!;
      const result=trimMesh(source,plane);
      commit({sceneMeshes:live.sceneMeshes.map(m=>m===source ? result : m)});
      log("result",zh ? "Trim：已裁切网格，切口未封闭，不可测实体体积。"
        : "Trim: clipped the mesh, without a cap. The result is not a closed solid.");
    } catch(error) {
      log("error","Trim: "+(error instanceof Error ? error.message : String(error))+
        (zh ? " 未修改模型。" : " No geometry changed."));
    }
    return;
  })();
  if (name==="Split") return (async () => {
    const request=selectedMeshIdsRef.current.length===1 ? captureMeshTargets(readMeshScope()) : null;
    const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
    if (!request) {
      log("error",zh ? "Split：请只选一个未锁定、可见且无关联的独立网格。" :
        "Split: select one visible, unlocked standalone document mesh without links.");
      return;
    }
    try {
      const units=rhinoOptionsRef.current.units;
      const {splitPatch,splitPlane}=await import("../../rhino/splitMesh");
      const live=readMeshScope();
      if (!request.matches(live) || units!==rhinoOptionsRef.current.units) throw Error("Document changed. Select again.");
      const ids=[uid("mesh"),uid("mesh")];
      if (live.previews.some(m=>ids.includes(m.id)) || ids.some(id=>live.blocked.has(id))) throw Error("Invalid result ID.");
      commit(splitPatch(request.picked[0],splitPlane(parsed.rawArgs,units),live.sceneMeshes,live.archPropsMap,ids));
      lastCreatedIdsRef.current=ids;
      log("result",zh ? "Split：已生成两个开口网格，未补盖。可测面积，不可用作实体体积。" :
        "Split: two open meshes, no caps. Measure surface area, not solid volume.");
    } catch(error) {
      log("error","Split: "+(error instanceof Error ? error.message : String(error)));
    }
    return;
  })();
  return NEXT_COMMAND;
}
