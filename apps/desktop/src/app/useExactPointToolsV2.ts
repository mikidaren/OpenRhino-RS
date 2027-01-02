import {ownsExactOrganizationOccurrencesV2} from "./exactInteractionSelectionV2";
import {queryQuantity} from "./exactQuantitiesV2";
import {captureExactLayerCreationV2,type ExactLayerCreationV2} from "./exactLayerCreationV2";
import {useCallback, useRef, useEffect} from "react";
import type {MeasurementUnit} from "../core/measurement";
import type {CameraPreset, InteractiveSessionState, InteractiveViewportPointSource} from "../types/blueprint";
import {isCurrentViewportGesture, subscribeViewportInteractionTransition, viewportInteractionGeneration} from "../rhino/interactionPreference";
import {effectiveCPlaneForPane,sameCPlane, WORLD_FRONT_CPLANE, WORLD_RIGHT_CPLANE, WORLD_TOP_CPLANE, type CPlaneState, type CPlanePt} from "../viewport/cplane";
import type {useExactWorkbenchV2} from "./useExactWorkbenchV2";
import type {DocumentStore} from "./documentStore";
import type {LayerState} from "./types";
import {CREATING_EXACT_GEOMETRY} from "./slowExactCreationNotice";
import {runExactAppPrimitiveV2} from "./exactAppSessionV2";
import {exactPrimitiveV2Command,type ExactPrimitiveNameV2} from "./exactPrimitiveV2";
import {exactBoxHeightPreviewV2,isExactBoxPickerV2} from "../rhino/interactive";
import {createOrientedBoxDraftV2} from "./orientedBoxDraftV2";
import {useExactContourV2} from "./exactContourAppV2";
import {useExactLineAppToolV2, type ExactLineToolPortsV2} from "./exactLineAppToolV2";
import {useExactMoveAppToolV2} from "./exactMoveAppToolV2";
import type {ExactAlignAppPortsV2} from "./exactAlignAppToolV2";
import {useExactAngleAppToolV2} from "./exactAngleAppToolV2";
import {uid} from "./sceneHelpers";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {useExactOrganizationV2} from "./exactOrganizationV2";
import {useOrientedBoxV2} from "./useOrientedBoxV2";
import {boxPlaneEquals} from "../rhino/orientedBoxGesture";

type Workbench = ReturnType<typeof useExactWorkbenchV2>;
type ArmPrimitive = Parameters<typeof runExactAppPrimitiveV2>[0]["arm"];
type Ports = Pick<Workbench, "exactV2" | "viewV2" | "exactPicks" | "primitiveGate" | "paintBoxPreview"> & {
  documentStore: Pick<DocumentStore<unknown>, "session" | "revision" | "subscribe" | "getKernelReadProjectionV2">;
  armExactSelectionRetention?:Workbench["armExactSelectionRetention"];
  subobjectAllowed?(bodyId:string):boolean;
  exactEligible(): boolean;
  log: ExactLineToolPortsV2["report"];
  units: MeasurementUnit;
  zh: boolean;
  readUnits(): MeasurementUnit;
  readPlane(): CPlaneState;
  readPlaneVersion?():number;
  hoverPoint?:CPlanePt;
  readLayer(): string;
  readShellLayer?():LayerState|undefined;
  readLayerVersion():number;
  layerExists(name:string):boolean;
  readSession(): InteractiveSessionState | null;
  setSession(next: InteractiveSessionState | null): void;
  isPerspective(): boolean;
  isModelView?(): boolean;
  /** Current clipping state, supplied by the viewport owner. An older host
   * without this read cannot opt selection commands into multi-pane mode. */
  isClippingActive?(): boolean;
  readActivePreset?(): CameraPreset;
  isSingleLayout?(): boolean;
  isDefaultLayerWritable(): boolean;
  isGrouped(): boolean;
  contourBusy(): boolean;
  exactEditSubmitting(): boolean;
  focusCanvas(): void;
  armPrimitive(name: ExactPrimitiveNameV2, ...pick: Parameters<ArmPrimitive>): void;
  markCommit(): void;
};

type PrimitiveHost = Pick<Ports, "documentStore" | "readUnits" | "readPlane" | "primitiveGate" |
  "isDefaultLayerWritable" | "isGrouped">;

/** A point capture can finish before Rust finishes opening a blank project.
 * A click never authorizes the deferred operation against a changed document,
 * command, viewport, plane, default layer, or unit system. */
export function capturePrimitiveAuthorityV2(host: PrimitiveHost, authorized?: () => boolean) {
  const units = host.readUnits(), plane = host.readPlane(), mode = viewportInteractionGeneration();
  const {session, revision} = host.documentStore, owns = host.primitiveGate.request();
  return {units, plane, valid: () => owns() && authorized?.() !== false &&
    host.documentStore.session === session && host.documentStore.revision === revision &&
    host.isDefaultLayerWritable() && !host.isGrouped() && host.readPlane() === plane &&
    isCurrentViewportGesture(mode) && host.readUnits() === units};
}

type PointSession = Pick<InteractiveSessionState, "commandName" | "viewportPointFrame" | "exactCurveConstruction">;
type RouteTools = {
  line: Pick<ReturnType<typeof useExactLineAppToolV2>, "point">;
  angle: Pick<ReturnType<typeof useExactAngleAppToolV2>, "point">;
  move: Pick<ReturnType<typeof useExactMoveAppToolV2>, "point">;
  contour: Pick<ReturnType<typeof useExactContourV2>, "pick">;
};

export function workbenchOwnsPointSessionV2(session: PointSession) {
  return !!session.viewportPointFrame || !!session.exactCurveConstruction || session.commandName === "ExtrudeContour";
}

/** Called before the ordinary gesture interpreter. A claimed exact point,
 * including one rejected by its own tool, must never fall through to mesh authoring. */
export function dispatchWorkbenchPointV2(session: PointSession, tools: RouteTools, point: CPlanePt,
  snap?: unknown, source?: InteractiveViewportPointSource) {
  if (session.viewportPointFrame) {
    const tool = session.commandName === "Line" ? tools.line : (session.commandName === "Angle" || session.commandName === "Distance") ? tools.angle : tools.move;
    void tool.point(point, source);
    return true;
  }
  if (session.commandName !== "ExtrudeContour") return false;
  tools.contour.pick(point, snap as {point:CPlanePt} | null | undefined,source?.pane);
  return true;
}

/** Point-tool intents share a published owner and viewport frame. The tools
 * still own distinct start/finish semantics: Angle is read-only and Move
 * cannot promote the writable default-layer check into an edit lease. */
export function useExactPointToolsV2(ports: Ports) {
  const live = useRef(ports);
  live.current = ports;
  const captureLayerCreation=useCallback((allowProvision=false)=>captureExactLayerCreationV2(()=>{
    const p=live.current;
    return {session:p.documentStore.session,workspaceRevision:p.documentStore.revision,layerName:p.readLayer(),
      layerVersion:p.readLayerVersion(),selectionVersion:p.exactPicks.version,view:p.documentStore.getKernelReadProjectionV2(),
      owner:p.exactV2.active(),lease:p.exactV2.current(),phase:p.exactV2.active()?.controller.state().phase,revision:p.exactV2.active()?.controller.state().revision,defaultWritable:p.isDefaultLayerWritable()&&!p.isGrouped(),shellLayer:p.readShellLayer?.(),grouped:p.isGrouped()};
  },undefined,allowProvision),[]);

  const lineLayerReady=useCallback(()=>captureLayerCreation().kind==="ready",[captureLayerCreation]);

  const observe = (fn: () => void) => {
    const a = ports.documentStore.subscribe(fn), b = subscribeViewportInteractionTransition(fn);
    return () => {a(); b();};
  };
  const exactContour = useExactContourV2({
    operation: ports.exactV2, eligible: ports.exactEligible, readPlane:ports.readPlane,
    readSession:() => ports.documentStore.session, readViewportEpoch:viewportInteractionGeneration,
    viewReady: () => ports.isModelView?.()??ports.isPerspective(),
    captureLayerCreation,readPreset:ports.readActivePreset,hoverPoint:ports.hoverPoint,paintNativePreview:ports.paintBoxPreview,
    canStart: () => !ports.readSession() && !ports.contourBusy() && !ports.isGrouped() && !ports.exactEditSubmitting(),
    observeAuthority:observe,
    setSession(next) {
      if (!next && ports.readSession()?.commandName !== "ExtrudeContour") return;
      ports.setSession(next);
    },
    bodyId:() => uid("body"), focusCanvas:ports.focusCanvas, log:ports.log, units:ports.units, zh:ports.zh,
  });
  const orientedBox=useOrientedBoxV2({
    operation:ports.exactV2,eligible:ports.exactEligible,readSession:ports.readSession,setSession:ports.setSession,
    readPlane:ports.readPlane,readPlaneVersion:()=>ports.readPlaneVersion?.(),readUnits:ports.readUnits,
    readPreset:()=>ports.readActivePreset?.()??"perspective",single:()=>ports.isSingleLayout?.()??true,
    modelAllowed:()=>(ports.isModelView?.()??ports.isPerspective())&&!(ports.isClippingActive?.()??!ports.isPerspective())&&
      !live.current.isGrouped(),
    canStart:()=>!ports.exactEditSubmitting(),hoverPoint:ports.hoverPoint,paint:ports.paintBoxPreview,
    id:()=>uid("body"),report:ports.log,committed:ports.markCommit,
  });
  const boxDraft=useRef<{id:string;owns():boolean;draft:ReturnType<typeof createOrientedBoxDraftV2>}>();
  const retireBoxDraft=useCallback(()=>{
    const pending=boxDraft.current?.draft.retire();
    boxDraft.current=undefined;
    return pending;
  },[]);
  useEffect(()=>{
    const box=boxDraft.current,session=live.current.readSession(),point=live.current.hoverPoint;
    if(!box)return;
    if(!isExactBoxPickerV2(session,box.owns)){void retireBoxDraft();return;}
    const pick=point&&live.current.exactV2.current()&&exactBoxHeightPreviewV2(session,point);
    box.draft.hover(pick?exactPrimitiveV2Command(pick.intent,box.id,pick.frame)??undefined:undefined);
  });
  useEffect(()=>()=>{void retireBoxDraft();},[retireBoxDraft]);
  const runExactPrimitiveV2 = useCallback((name:ExactPrimitiveNameV2, raw:string, argsOnly:boolean, authorized?:()=>boolean, pinned?:import("./exactAppSessionV2").PinnedPrimitiveOwnerV2, creation?:ExactLayerCreationV2) => {
    const p = live.current;
    const capture=creation??captureLayerCreation();
    if(capture.kind==="rejected"){p.log("info",name+": "+capture.reason);return Promise.resolve();}
    const {units,plane:rawPlane,valid}=capturePrimitiveAuthorityV2({...p,isDefaultLayerWritable:capture.current},authorized);
    const plane=effectiveCPlaneForPane(rawPlane,p.readActivePreset?.()??"perspective");
    if(name==="Box"&&!raw.trim()&&!argsOnly&&(capture.authored||!boxPlaneEquals(plane,WORLD_TOP_CPLANE)||p.isSingleLayout?.()===false)){
      orientedBox.start({plane,rawPlane,units,valid,creation:capture});return Promise.resolve();
    }
    const boxId=name==="Box"&&!raw.trim()&&!argsOnly?uid("body"):undefined;
    return runExactAppPrimitiveV2({
      name, raw, units, plane, argsOnly, pickAllowed:true,creation:capture,
      operation:p.exactV2, pinned, eligible:p.exactEligible, id:() => boxId??uid("body"),
      canStart:() => !p.readSession() && !p.exactEditSubmitting(), valid,
      arm(submit,pickValid) {
        if(!boxId){p.armPrimitive(name,submit,pickValid);return;}
        void retireBoxDraft();
        const operation=p.exactV2;
        // A passive Box draft cannot suspend the authoring slot or the picker.
        const owns=()=>pickValid();
        const current=()=>boxDraft.current?.owns===owns&&owns()&&isExactBoxPickerV2(live.current.readSession(),owns);
        const draft=createOrientedBoxDraftV2({
          current,readOnly:true,
          paint(ghost){if(boxDraft.current?.owns===owns)live.current.paintBoxPreview(ghost);},
          async peek(command,signal){
            const owner=operation.active(),lease=operation.current();
            if(!current()||!owner||!lease||!owner.controller.canSave())return;
            const result=await owner.controller.peekBoxDraft(lease,command,signal);
            if(!current()||operation.active()!==owner||operation.current()?.documentId!==lease.documentId||
               operation.current()?.revision!==lease.revision||result.kind!=="projection")return;
            const v=result.projection;
            return {lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};
          },
        });
        boxDraft.current={id:boxId,owns,draft};
        p.armPrimitive(name,async pick=>{
          await (boxDraft.current?.owns===owns?retireBoxDraft():draft.retire());
          await submit(pick);
        },owns);
      },
      progress:()=>p.log("info",name+": "+CREATING_EXACT_GEOMETRY),
      report(result) {
        if (result === "published") {p.markCommit(); p.log("result", "Created exact "+name+".");}
        else p.log("error",name+": "+result+".");
      },
    });
  }, [orientedBox,captureLayerCreation,retireBoxDraft]);
  const transformCPlane = (rawPlane:CPlaneState, preset?:CameraPreset, single=true) => {
    if (single && sameCPlane(rawPlane, WORLD_TOP_CPLANE)) {
      if (preset === "front" || preset === "back") return WORLD_FRONT_CPLANE;
      if (preset === "right" || preset === "left") return WORLD_RIGHT_CPLANE;
    }
    return rawPlane;
  };
  const frameForView = (requirePerspective:boolean) => {
    const owner = ports.exactV2.active(), lease = ports.exactV2.current();
    if (!owner || !lease || (requirePerspective&&!ports.isPerspective()) || ports.isGrouped()) return;
    return {...lease, owner, cplane:ports.readPlane(), viewportGeneration:viewportInteractionGeneration()};
  };
  const frameForTransform = () => {
    const owner = ports.exactV2.active(), lease = ports.exactV2.current();
    const modelView = ports.isModelView ? ports.isModelView() : ports.isPerspective();
    if (!owner || !lease || !modelView || ports.isGrouped()) return;
    const rawPlane = ports.readPlane();
    const cplane = transformCPlane(rawPlane, ports.readActivePreset?.(), ports.isSingleLayout?.() ?? true);
    return {...lease, owner, cplane, baseCPlane:rawPlane, viewportGeneration:viewportInteractionGeneration()};
  };
  const readFrame=()=>frameForView(true);
  const readTransform=(getFrame:()=>ReturnType<typeof frameForTransform>)=>{
    const frame=getFrame(),selection=ports.exactPicks.get();
    const binding=ports.viewV2;
    if(!frame||!binding)return;
    // Current host visibility can change without a native model revision.
    // Keep every original pick in the snapshot; reject the complete component
    // command if any member is no longer available, never promote the root.
    const editable=ports.subobjectAllowed?{...binding,owns:(pick:Parameters<typeof binding.owns>[0])=>
      binding.owns(pick)&&live.current.subobjectAllowed?.(pick.bodyId)!==false}:binding;
    return {frame,selection,binding:editable,units:ports.readUnits()};
  };
  const point = {readSession:ports.readSession, setSession:ports.setSession, observe, report:ports.log};
  const execute: ExactLineToolPortsV2["execute"] = (lease, command,creation,instance) => {
    if(instance&&command.type==="super_line"){
      const {id,start,end}=command;
      return live.current.exactV2.active()!.controller.execute(lease,{type:"document_edit",edit:{
        kind:"block",edit:{operation:"pencil",instance,id,start,end,object_id:crypto.randomUUID()}
      }});
    }
    const prepared=creation?.wrap(command,lease);
    if(prepared?.kind==="rejected")return Promise.resolve({kind:"rejected",code:"invalidLayer",message:prepared.reason});
    return live.current.exactV2.active()?.controller.execute(lease,prepared?.command??command) ?? Promise.resolve({kind:"rejected",code:"ownerUnavailable"});
  };
  const movePorts:ExactAlignAppPortsV2={
    ...point, readFrame:frameForTransform,
    alignPreview:{
      paint:ghost=>live.current.paintBoxPreview(ghost),
      async peek(lease,command){
        const operation=live.current.exactV2,owner=operation.active();
        const result=await owner?.controller.peekM2(lease,command);
        if(!owner||owner!==live.current.exactV2.active()||result?.kind!=="projection")return;
        const v=result.projection;
        return {lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};
      },
    },
    observe(fn) {const a=observe(fn), b=ports.exactPicks.subscribe(fn);return ()=>{a();b();};},
    read:()=>readTransform(frameForTransform),readExplicit:()=>readTransform(frameForTransform),
    executeCopies:(lease, sourceId, deltas) => ports.exactV2.active()?.controller.copyBodiesTranslated(lease,
      deltas.map(([x,y,z])=>({sourceId,newBodyId:uid("body"),displacement:{x,y,z}}))) ??
      Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    async execute(lease,command){
      const owner=ports.exactV2.active();
      if(!owner)return {kind:"rejected",code:"ownerUnavailable"};
      const retire=command.type==="transform_subobject"||command.type==="transform_subobjects"||command.type==="extract_subobject"||command.type==="copy_transform_subobject"
        ?ports.armExactSelectionRetention?.(ports.exactPicks.get()):undefined;
      try {
        const result=await owner.controller.execute(lease,command);
        if(result.kind!=="published")retire?.();
        return result;
      }catch(error){retire?.();throw error;}
    },
  };
  const exactMove=useExactMoveAppToolV2(movePorts);
  const exactLine = useExactLineAppToolV2({
    ...point, id:() => uid("curve"), execute, captureLayerCreation, hover:()=>live.current.hoverPoint,
    read(creation) {
      // Keep the raw CPlane stable across panes; the existing any-pane resolver
      // chooses the corresponding orthogonal work plane for each actual hit.
      const modelView=ports.isModelView?.()??ports.isPerspective();
      const unclipped=ports.isClippingActive?!ports.isClippingActive():ports.isPerspective();
      const frame = modelView&&unclipped?frameForView(false):undefined;
      return frame?.owner.controller.canSave() && (creation?creation.current():lineLayerReady()) ? {frame, units:ports.readUnits()} : undefined;
    },
  });
  const pencil=ports.readSession(),cursor=ports.hoverPoint;
  useEffect(()=>{
    if(!pencil?.exactPencilReset||(!pencil.pickedPoints.length&&pencil.pencilSurfaceMode!=="ring")||!cursor)return;
    let current=true,painted=false;
    const timer=setTimeout(async()=>{
      const candidate=exactLine.candidate(cursor);
      const owner=live.current.exactV2.active();
      if(!candidate||!owner)return;
      const {lease,command}=candidate;
      const view=await owner.controller.peekPencil(lease,command);
      if(!current||!view||live.current.readSession()!==pencil||owner!==live.current.exactV2.active())return;
      const curves=view.curveCaches??[];
      if(!view.caches.length&&!curves.length)return;
      painted=true;
      live.current.paintBoxPreview({pencil:true,lease,bodies:view.caches,curves,points:view.pointCaches??[]});
    },90);
    return ()=>{
      current=false;
      clearTimeout(timer);
      if(painted)live.current.paintBoxPreview(undefined);
    };
  },[pencil,cursor?.[0],cursor?.[1],cursor?.[2],exactLine]);
  const exactAngle = useExactAngleAppToolV2({
    ...point,
    read() {
      // Stable raw CPlane, with each actual hit resolved by its own pane.
      const modelView=ports.isModelView?.()??ports.isPerspective();
      const unclipped=ports.isClippingActive?!ports.isClippingActive():ports.isPerspective();
      const frame=modelView&&unclipped?frameForView(false):undefined;
      return frame?{frame}:undefined;
    },
    units:ports.readUnits,
    async measure(lease,intent,signal) {
      const result=await queryQuantity(ports.exactV2,lease,{measurement:intent});
      return signal.aborted?undefined:result?.measurement?.degrees;
    },
    async measureDistance(lease,intent,signal) {
      const result=await queryQuantity(ports.exactV2,lease,{measurement:intent});
      return signal.aborted?undefined:result?.measurement?.metres;
    },
  });
  const exactOrganization=useExactOrganizationV2({
    startPencil:instance=>exactLine.start(undefined,true,[],instance),
    view:()=>ports.documentStore.getKernelReadProjectionV2(),owner:()=>ports.exactV2.active()?.controller,
    session:()=>ports.documentStore.session,
    selection:()=>{
      const snapshot=ports.exactPicks.get();
      if(!ownsExactOrganizationOccurrencesV2(snapshot,ports.isClippingActive?.()??!ports.isPerspective()))return;
      return resolveExactBatchSelectionV2(snapshot,ports.viewV2)?.targets.map(t=>t.id);
    },
    hasSubSelection:()=>{const s=ports.exactPicks.get();return s.body?.intent==="subObject"||!!s.subObjects?.length;},
    sessionState:ports.readSession,present:ports.setSession,clear:ports.exactPicks.clear,
    report:ports.log,readLayer:ports.readLayer,layerExists:ports.layerExists,readPlane:ports.readPlane,
    readUnits:ports.readUnits,readActivePreset:ports.readActivePreset,
    modelAllowed:()=>(ports.isModelView?.()??ports.isPerspective())&&!ports.isGrouped()&&!ports.exactEditSubmitting(),
    selectionAllowed:()=>(ports.isModelView?.()??ports.isPerspective())&&
      (ports.isClippingActive?!ports.isClippingActive():ports.isPerspective())&&!ports.isGrouped()&&!ports.exactEditSubmitting(),
    pickAllowed:()=>(ports.isModelView?.()??ports.isPerspective())&&
      (ports.isClippingActive?!ports.isClippingActive():ports.isPerspective())&&!ports.isGrouped()&&!ports.exactEditSubmitting(),
  });
  return {exactContour, runExactPrimitiveV2, exactMove, exactLine, exactAngle, lineLayerReady, captureLayerCreation, exactOrganization};
}
