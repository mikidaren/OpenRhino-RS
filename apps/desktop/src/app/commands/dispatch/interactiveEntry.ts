import type { CommandLog,BeginInteractiveCommand } from "./commandContracts";
import type { captureFacePick } from "../../rhino/pushPullEdit";
import { isCurrentViewportGesture } from "../../../rhino/interactionPreference";
import { lockFacePlane } from "../../../rhino/facePlane";
import { editableFaceSource } from "../../rhino/pushPullEdit";
import { isInteractiveViewportCommand } from "../../../rhino/interactive";
import { parsePolarAxis } from "../../../rhino/polarAxis";
import { includesCurveTargets } from "../../../rhino/translateCurves";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { RhinoOptionsState,InteractiveSessionState,SubObjectSelection,TriMeshData,CurveData } from "../../../types/blueprint";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { LayerState } from "../../types";
import type { ClippingPlaneConfig } from "../../../viewport/controlPoints";
import type { CPlaneState } from "../../../viewport/cplane";
import type { ParsedCommand } from "../../../rhino/commands";

export interface InteractiveEntryPorts {
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  layersRef: React.MutableRefObject<LayerState[]>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  clippingPlaneRef: React.MutableRefObject<ClippingPlaneConfig>;
  cplaneRef: React.MutableRefObject<CPlaneState>;
  log: CommandLog;
  resolveSelected: () => TriMeshData[];
  resolveSelectedCurves: () => CurveData[];
  pickedFace: React.MutableRefObject<ReturnType<typeof captureFacePick>>;
  readFaceDocument: (id: string) => { session: {}; revision: number; face: SubObjectSelection | null; selectedMeshIds: string[]; selectedCurveIds: string[]; meshes: TriMeshData[]; layers: LayerState[]; locked: string[]; hidden: string[]; deleted: string[]; linked: boolean; };
  beginInteractiveSession: BeginInteractiveCommand;
}
export interface InteractiveEntryInput {
  polarAxis: ReturnType<typeof parsePolarAxis> | undefined;
  parsed: ParsedCommand;
  name: string;
  toolGeneration: number;
  options: Record<string, string>;
}

export function routeInteractiveEntry(ports: InteractiveEntryPorts, input: InteractiveEntryInput): CommandRouteResult {
  const {
    groupEditCtxRef, rhinoOptionsRef, exactRegistry, layersRef, activeLayerRef, interactiveSessionRef,
    subObjectRef, clippingPlaneRef, cplaneRef, log, resolveSelected, resolveSelectedCurves, pickedFace,
    readFaceDocument, beginInteractiveSession,
  } = ports;
  const { parsed, name, toolGeneration, options, polarAxis } = input;
  if (name === "Polyline") {
    const requested = parsed.rawArgs.trim();
    const face = subObjectRef.current;
    const explicit = /^OnFace\b/i.test(requested);
    // A real Rhino subface selection is explicit user intent. Leave
    // ordinary CPlane drawing, macros, and SketchUp's keys untouched.
    const inferFace = !parsed.inMacro && !parsed.hasExplicitArgs && !requested &&
      face?.kind === "face";
    if (explicit || inferFace) {
      const pick = pickedFace.current, layer = activeLayerRef.current;
      const source = face && editableFaceSource(face.meshId,readFaceDocument(face.meshId));
      const current = () => !!pick?.current() && pickedFace.current === pick && !exactRegistry.current &&
        !clippingPlaneRef.current.enabled && !groupEditCtxRef.current && layer === activeLayerRef.current &&
        layersRef.current.some(l => l.name === layer && !l.layerHidden && !l.layerLocked);
      const plane = face && source && !interactiveSessionRef.current &&
        (!explicit || /^OnFace$/i.test(requested)) && lockFacePlane(source,face,current);
      if (!plane) {
        log("error",rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? "Polyline OnFace：所选面不能用于贴面绘制。请选择可编辑的无孔凸平面（2–128 个三角面），关闭剖切并使用可写图层；如需在工作平面绘制，请先取消面选择。"
          : "Polyline OnFace: cannot draw on this face. Choose an editable convex planar face without holes (2–128 triangles), turn off clipping, and use a writable layer. Clear the face selection to draw on the CPlane.");
        return;
      }
      beginInteractiveSession(name, {}, [], null, undefined, plane);
      return;
    }
  }

  if ((name === "Block" || name === "Insert") && (!parsed.hasExplicitArgs ||
      (name === "Insert" && !!options.Name && parsed.explicitOptions?.size === 1 && parsed.explicitOptions.has("Name")))) {
    const ids = name === "Block" ? [...resolveSelected().map(m=>m.id),
      ...resolveSelectedCurves().flatMap(c=>c.id ? [c.id] : [])] : [];
    beginInteractiveSession(name,name === "Insert" && options.Name ? {Name:options.Name} : {},ids);
    return;
  }

  /* ---- Interactive viewport commands (no explicit args → point-picking) ---- */
  if (name === "Scale2D" && parsed.hasExplicitArgs) {
    log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? "Scale2D：请单独运行命令，拾取基点，再输入一个世界 XY 等比缩放系数或拾取两个参考点。Copy 可在拾取时设置。未修改模型。"
      : "Scale2D: start the command without arguments, pick a base, then enter one world XY scale factor or pick two reference points. Set Copy while picking. Model unchanged.");
    return;
  }

  if (polarAxis?.error) { log("error",polarAxis.error); return; }
  const polarPick = name==="ArrayPolar" && /^axis\s*=\s*(cplane|worldz)$/i.test(parsed.rawArgs.trim());
  const centerArcPick = (name==="ArcCenter"||name==="Pie") && !parsed.inMacro &&
    (!parsed.hasExplicitArgs || /^direction\s*=\s*(cw|ccw)$/i.test(parsed.rawArgs.trim()));
  if((name==="ArcCenter"||name==="Pie")&&!centerArcPick){
    log("error",`${name}: start the viewport tool with no arguments, or Direction=CW/CCW.`);
    return;
  }
  const dotPick = name === "Dot" && !parsed.inMacro && (!options.Point || !options.Text?.trim());
  const rect3PtPick = name === "Rectangle" && !parsed.inMacro && /^_?3point$/i.test(parsed.rawArgs.trim());
  const arc3PtPick = name === "Arc" && !parsed.inMacro && /^_?startpoint\s+_?throughpoint$/i.test(parsed.rawArgs.trim());
  const chainPick=name==="DimContinue"&&!parsed.inMacro&&(/^Direction=(Auto|Horizontal|Vertical|Aligned)$/i.test(parsed.rawArgs.trim())||!parsed.hasExplicitArgs);
  if ((!parsed.hasExplicitArgs || polarPick || centerArcPick || dotPick || rect3PtPick || arc3PtPick || chainPick) && isInteractiveViewportCommand(name)) {
    // Lazy command modules can load across a controls change before any
    // picker exists to retire. Typed non-interactive commands are distinct.
    if(!isCurrentViewportGesture(toolGeneration)){
      log("info",rhinoOptionsRef.current.appearance.language==="zh-CN"?"操作习惯已切换，请重新启动待拾取工具。":"Controls changed. Start the picking tool again.");
      return;
    }
    const transformCommandNames = new Set(["Move", "Copy", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "Mirror", "ArrayLinear", "ArrayPolar", "Array"]);
    if (transformCommandNames.has(name)) {
      const targetIds = resolveSelected().map((m) => m.id);
      if (includesCurveTargets(name)) targetIds.push(...resolveSelectedCurves().flatMap(c => c.id ? [c.id] : []));
      /* Rhino verb-noun: with nothing preselected, interactive.ts enters
         post-selection (`__selecting`) instead of aborting. */
      beginInteractiveSession(name, polarPick ? {...options,Axis:polarAxis?.normal ? "CPlane" : "WorldZ"} : name === "ArrayLinear" ? {} : {...options}, targetIds);
      return;
    }
    const initialOptions = rect3PtPick
      ? { ...options, "3Point": "Yes" }
      : arc3PtPick
        ? { ...options, ThroughPoint: "Yes" }
        : { ...options };
    beginInteractiveSession(name, initialOptions, [], undefined, undefined, undefined,
      name === "Circle" && !parsed.inMacro && !parsed.hasExplicitArgs,
      name === "Rectangle" && !parsed.inMacro && !parsed.hasExplicitArgs);
    return;
  }
  return NEXT_COMMAND;
}
