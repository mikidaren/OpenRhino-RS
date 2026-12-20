import { defaultArchProps } from "../rhino/arch";
import { resetSketchPencilStroke, type SessionStepOutcome } from "../rhino/interactive";
import { viewportInteractionProfile } from "../rhino/interactionPreference";
import { superLineFaceSplitPreference } from "../rhino/superLineFaceSplitPreference";
import type { ArchObjectProps, CommandLogEntry, CurveData, InteractiveSessionState, PencilSurfaceRimHit, TriMeshData } from "../types/blueprint";
import { MAX_OWNED_PENCIL_EDGES, planPencilClosure } from "./rhino/pencilStroke";
import { planSuperLineSplit, type SuperLineEdgeReceipt } from "./rhino/superLineSplit";
import { uid } from "./sceneHelpers";
import type { createSketchRectangleDividerEditor } from "./sketchRectangleDividerEdit";
import type { DocSnapshot, Pt } from "./types";
import type { useProfileTools } from "./useProfileTools";

type ProfileState = Pick<ReturnType<typeof useProfileTools>, "superLines" | "pencilDraft">;
type ScenePort = {
  documentStore: { readonly session: object; readonly revision: number; readonly marker: number };
  layer: string;
  zh: boolean;
  layerWritable(): boolean;
  mayCreateGeometry(): boolean;
  canSplit(curve: CurveData): boolean;
  modelIds(): ReadonlySet<string>;
  makeDividerEditor?: (viewLease:()=>object) => Pick<ReturnType<typeof createSketchRectangleDividerEditor>, "captureRim" | "splitAtClick">;
  readCurves(): CurveData[];
  readMeshes(): TriMeshData[];
  readArch(): Record<string, ArchObjectProps>;
  uniqueCurveName(base: string): string;
  uniqueMeshName(base: string): string;
  commit(patch: Partial<DocSnapshot>): void;
  setSession(next: InteractiveSessionState | null): void;
  created(id: string, curve: CurveData | null): void;
  committed(): void;
  log(kind: CommandLogEntry["kind"], text: string): void;
};

/** A returned outcome continues through the shared picker pipeline; undefined
 * means this controller already consumed the click (including atomic refusal).
 * Readers are live: commit may replace the curve array or advance the revision. */
export function applySuperLineOutcome(host: ScenePort & ProfileState, pencil: InteractiveSessionState,
  outcome: SessionStepOutcome, edgeReceipt?: SuperLineEdgeReceipt, rimReceipt?: PencilSurfaceRimHit): SessionStepOutcome | undefined {
  const {documentStore, layer, zh, pencilDraft, superLines, canSplit, commit, uniqueMeshName, uniqueCurveName, log}=host;
  const previous=pencilDraft.current?.picker===pencil ? pencilDraft.current : undefined;
  const remember=(picker:InteractiveSessionState,edges:CurveData[] | null,anchor?:SuperLineEdgeReceipt,rim?:PencilSurfaceRimHit)=>{
    pencilDraft.current={picker,document:documentStore.session,revision:documentStore.revision,
      marker:documentStore.marker,layer,edges,anchor,rim,
      rimPreference:rim ? previous?.rim===rim ? previous.rimPreference : superLineFaceSplitPreference() : undefined};
  };
  if (viewportInteractionProfile()!=="sketchup" ||
      !host.layerWritable()) {
    pencilDraft.current=undefined;
    outcome={status:"cancel",session:null,logMessage:zh
      ? "SuperLine：请选择可写图层。未添加线段。" : "SuperLine: use a writable layer. No edge added."};
  } else if (previous && (previous.document!==documentStore.session || previous.revision!==documentStore.revision ||
      previous.marker!==documentStore.marker || previous.layer!==layer)) {
    pencilDraft.current=undefined;
    outcome={status:"continue",session:resetSketchPencilStroke(pencil),logMessage:zh
      ? "模型或图层已变更，请重新选择 SuperLine 起点。" : "The model or layer changed. Pick a new SuperLine start."};
  } else if (outcome.status==="continue" && outcome.session) {
    const anchor=!pencil.pickedPoints.length&&outcome.session.pickedPoints.length===1
      ? edgeReceipt : previous?.anchor;
    const acquiring=!pencil.pickedPoints.length&&outcome.session.pickedPoints.length===1;
    remember(outcome.session,previous?.edges===null ? null : previous?.edges ?? [],anchor,acquiring?rimReceipt:previous?.rim);
  } else if (outcome.status==="commit" && outcome.session && outcome.newCurves?.length===1 &&
      host.mayCreateGeometry()) {
    const edge={...outcome.newCurves[0]!,id:uid("crv"),layer,name:uniqueCurveName("Line"),
      color:outcome.newCurves[0]!.color || [61,211,245] as Pt};
    const prior=previous?.edges===null ? null : previous?.edges ?? [];
    const trusted=([previous?.anchor,edgeReceipt] as const)
      .flatMap((receipt,i)=>receipt&&!prior?.includes(receipt.curve)
        ? [{receipt,endpoint:i as 0|1}] : []);
    const sameEdge=trusted.length===2&&trusted[0]?.receipt.curve===trusted[1]?.receipt.curve;
    const editable=trusted.filter(({receipt})=>canSplit(receipt.curve));
    const anchor=sameEdge ? trusted[0] : editable.length===1 ? editable[0] : undefined;
    const opposite=sameEdge ? trusted[1]?.receipt : undefined;
    const split=anchor&&planSuperLineSplit({
      curves:host.readCurves(),canEdit:canSplit,nextName:name=>uniqueCurveName(name+" segment"),
      modelIds:host.modelIds(),
    },edge,anchor.receipt,anchor.endpoint,opposite);
    if(opposite&&anchor&&canSplit(anchor.receipt.curve)&&!split){
      log("info",zh?"SuperLine：分割需要同一线段的两个有效内部捕捉点。未改动。"
        :"SuperLine: splitting requires two valid interior snaps on the same edge. Nothing changed.");
      return undefined;
    }
    if(split?.kind==="id-conflict"){
      log("error",zh?"SuperLine：目标编号与现有模型对象冲突，未改动。"
        :"SuperLine: an existing model object has a conflicting ID. Nothing changed.");
      return undefined;
    }
    if(split?.kind==="unauthorized-overlap"){
      // End this refused stroke so the status bar shows the reason, not a stale point prompt.
      pencilDraft.current=undefined;
      host.setSession(null);
      log("info",zh?"SuperLine：目前只能分割本次会话中用 SuperLine 创建的线。未添加重叠边。"
        :"SuperLine can only split lines drawn with SuperLine in this session. No overlapping edge added.");
      return undefined;
    }
    if(split?.kind==="overlap"){
      log("info",zh?"SuperLine：该段与已有线重合。请点选其他方向，未添加重复边。"
        :"SuperLine: this segment overlaps an existing line. Pick another direction; no duplicate edge added.");
      return undefined;
    }
    if(split?.kind==="interior-split"){
      const next=outcome.session,[,middleId]=split.lineage.ids;
      host.setSession(next);
      commit({sceneCurves:split.curves,selectedCurveIds:[middleId],selectedMeshIds:[]});
      for(const c of host.readCurves())if(c.id&&split.lineage.ids.includes(c.id))superLines.record(documentStore.session,c);
      host.created(middleId,host.readCurves().find(c=>c.id===middleId)??null);
      remember(next,null);
      log("result",zh?"已将原线分成三条可独立编辑的边。一次撤销可恢复。"
        :"Split the existing line into three editable edges. Undo restores the original.");
      host.committed();
      return undefined;
    }
    if(split?.kind==="split"){
      const next=outcome.session;
      host.setSession(next);
      commit({sceneCurves:split.curves,selectedCurveIds:[edge.id],selectedMeshIds:[]});
      const ids=[split.lineage.firstId,split.lineage.secondId,edge.id];
      for(const c of host.readCurves())if(c.id&&ids.includes(c.id))superLines.record(documentStore.session,c);
      host.created(edge.id,edge);
      // This stroke is now part of an existing edge network. Do not
      // pass it to the independent closed-stroke face builder.
      remember(next,null);
      log("result",zh?"已分割原线并添加接线。一次撤销可恢复。"
        :"Split the existing line and added the branch. Undo restores both.");
      host.committed();
      return undefined;
    }
    const first=previous?.rim,last=rimReceipt;
    if(first&&last&&first.source===last.source&&!edgeReceipt&&!previous?.anchor&&host.makeDividerEditor) {
      const view={};
      const editor=host.makeDividerEditor(()=>view);
      const a=editor.captureRim(first.source,first),b=editor.captureRim(last.source,last);
      const sameEndpoints=[first,last].every((r,i)=>r.point.every((v,k)=>v===([edge.points[i]!.x,edge.points[i]!.y,edge.points[i]!.z][k])));
      const divided=Boolean(previous.rimPreference===superLineFaceSplitPreference()&&a&&b&&sameEndpoints&&editor.splitAtClick(a,b));
      const next=resetSketchPencilStroke(outcome.session);
      host.setSession(next);remember(next,[]);
      if(divided){
        host.created(first.source.id,null);
        host.committed();
        log("result",zh?"已分成两个独立面。用 P 分别推拉，可撤销。":"Split into two surfaces. Use P to pull either face; Undo restores the rectangle.");
      } else log("info",zh?"只能沿同一未分割矩形的对边分面，未写入。":"Pick opposite edges of one editable, unsplit rectangle. Nothing changed.");
      return undefined;
    }
    const closure=prior && planPencilClosure(prior,edge,host.readCurves());
    const next=closure ? resetSketchPencilStroke(outcome.session) : outcome.session;
    host.setSession(next);
    if (closure?.face) {
      const mesh={...closure.face,id:uid("mesh"),name:uniqueMeshName(closure.face.name)};
      // Closing click atomically turns only our committed draft edges into mesh boundary edges.
      commit({sceneMeshes:[...host.readMeshes(),mesh],
        sceneCurves:host.readCurves().filter(curve=>!closure.consumed.has(curve)),
        selectedMeshIds:[mesh.id],selectedCurveIds:[],
        archPropsMap:{...host.readArch(),[mesh.id]:defaultArchProps(mesh)}});
      host.created(mesh.id,null);
      remember(next,[]);
      log("result",zh ? "已建立闭合平面。在透视视图按 P 推拉。"
        : "Planar face created. In Perspective, press P to Push/Pull.");
    } else {
      commit({sceneCurves:[...host.readCurves(),edge],selectedCurveIds:[edge.id],selectedMeshIds:[]});
      if(host.readCurves().includes(edge))superLines.record(documentStore.session,edge);
      host.created(edge.id,edge);
      remember(next,closure ? [] : prior && prior.length<MAX_OWNED_PENCIL_EDGES ? [...prior,edge] : null);
      log("result",closure ? (zh ? "无法建立单一平面，保留所画线段。"
        : "No single planar face could be made. The drawn edges were kept.") : outcome.logMessage ?? "SuperLine edge added.");
    }
    host.committed();
    return undefined;
  } else if (!outcome.session) pencilDraft.current=undefined;
  return outcome;
}
