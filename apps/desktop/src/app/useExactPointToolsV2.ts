import {captureExactLayerCreationV2,independentLayerCreationRefusalV2,captureIndependentLayerCreationGuardV2} from "./exactLayerCreationV2";
import {useCallback, useRef} from "react";
import type {MeasurementUnit} from "../core/measurement";
import type {CameraPreset, InteractiveSessionState, InteractiveViewportPointSource} from "../types/blueprint";
import {isCurrentViewportGesture, subscribeViewportInteractionTransition, viewportInteractionGeneration, viewportInteractionProfile} from "../rhino/interactionPreference";
import {sameCPlane, WORLD_FRONT_CPLANE, WORLD_RIGHT_CPLANE, WORLD_TOP_CPLANE, type CPlaneState, type CPlanePt} from "../viewport/cplane";
import type {useExactWorkbenchV2} from "./useExactWorkbenchV2";
import type {DocumentStore} from "./documentStore";
import {runExactAppPrimitiveV2} from "./exactAppSessionV2";
import type {ExactPrimitiveNameV2} from "./exactPrimitiveV2";
import {useExactContourV2} from "./exactContourAppV2";
import {useExactLineAppToolV2, type ExactLineToolPortsV2} from "./exactLineAppToolV2";
import {useExactMoveAppToolV2} from "./exactMoveAppToolV2";
import {useExactAngleAppToolV2} from "./exactAngleAppToolV2";
import {uid} from "./sceneHelpers";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {useExactOrganizationV2} from "./exactOrganizationV2";
import {useOrientedBoxV2} from "./useOrientedBoxV2";
import {primitiveBoxPlane,boxPlaneEquals} from "../rhino/orientedBoxGesture";

type Workbench = ReturnType<typeof useExactWorkbenchV2>;
type ArmPrimitive = Parameters<typeof runExactAppPrimitiveV2>[0]["arm"];
type Ports = Pick<Workbench, "exactV2" | "viewV2" | "exactPicks" | "primitiveGate" | "paintBoxPreview"> & {
  documentStore: Pick<DocumentStore<unknown>, "session" | "revision" | "subscribe" | "getKernelReadProjectionV2">;
  exactEligible(): boolean;
  log: ExactLineToolPortsV2["report"];
  units: MeasurementUnit;
  zh: boolean;
  readUnits(): MeasurementUnit;
  readPlane(): CPlaneState;
  readPlaneVersion?():number;
  hoverPoint?:CPlanePt;
  readLayer(): string;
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
    const tool = session.commandName === "Line" ? tools.line : session.commandName === "Angle" ? tools.angle : tools.move;
    void tool.point(point, source);
    return true;
  }
  if (session.commandName !== "ExtrudeContour") return false;
  tools.contour.pick(point, snap as {point:CPlanePt} | null | undefined);
  return true;
}

/** Point-tool intents share a published owner and viewport frame. The tools
 * still own distinct start/finish semantics: Angle is read-only and Move
 * cannot promote the writable default-layer check into an edit lease. */
export function useExactPointToolsV2(ports: Ports) {
  const live = useRef(ports);
  live.current = ports;
  const legacyCreationRefusal = useCallback(()=>{
    const p=live.current;
    return independentLayerCreationRefusalV2(p.documentStore.getKernelReadProjectionV2(),!!p.exactV2.active(),p.exactV2.current());
  },[]);
  const lineLayerReady = useCallback(() => live.current.isDefaultLayerWritable() && !live.current.isGrouped()&&!legacyCreationRefusal(), [legacyCreationRefusal]);
  const captureLayerCreation=useCallback(()=>captureExactLayerCreationV2(()=>{
    const p=live.current;
    return {session:p.documentStore.session,workspaceRevision:p.documentStore.revision,layerName:p.readLayer(),
      layerVersion:p.readLayerVersion(),selectionVersion:p.exactPicks.version,view:p.documentStore.getKernelReadProjectionV2(),
      owner:p.exactV2.active(),lease:p.exactV2.current(),defaultWritable:p.isDefaultLayerWritable()&&!p.isGrouped(),grouped:p.isGrouped()};
  }),[]);

  const observe = (fn: () => void) => {
    const a = ports.documentStore.subscribe(fn), b = subscribeViewportInteractionTransition(fn);
    return () => {a(); b();};
  };
  const exactContour = useExactContourV2({
    operation: ports.exactV2, eligible: ports.exactEligible, readPlane:ports.readPlane,
    readSession:() => ports.documentStore.session, readViewportEpoch:viewportInteractionGeneration,
    viewReady: () => ports.isPerspective() && lineLayerReady(),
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
      viewportInteractionProfile()==="rhino"&&!live.current.isGrouped(),
    canStart:()=>!ports.exactEditSubmitting(),hoverPoint:ports.hoverPoint,paint:ports.paintBoxPreview,
    id:()=>uid("body"),report:ports.log,committed:ports.markCommit,
  });
  const runExactPrimitiveV2 = useCallback((name:ExactPrimitiveNameV2, raw:string, argsOnly:boolean, authorized?:()=>boolean) => {
    const p = live.current;
    if(name==="Box"&&!raw.trim()&&!argsOnly&&!authorized&&p.documentStore.getKernelReadProjectionV2()?.documentGraph?.status==="ready"){
      const capture=captureLayerCreation(),plane=p.readPlane(),preset=p.readActivePreset?.(),single=p.isSingleLayout?.()??true;
      if(capture.kind==="rejected"){p.log("info","Box: "+capture.reason);return Promise.resolve();}
      if(!capture.authored||!single||!(preset==="top"||preset==="perspective")||!boxPlaneEquals(primitiveBoxPlane(plane,preset,single),WORLD_TOP_CPLANE)){
        p.log("info","Box on a native layer requires a single Top or Perspective viewport and the World Top construction plane.");return Promise.resolve();
      }
      const {units,valid}=capturePrimitiveAuthorityV2({...p,isDefaultLayerWritable:capture.current});
      orientedBox.start({plane,rawPlane:plane,units,valid,creation:capture});return Promise.resolve();
    }
    const refusal=legacyCreationRefusal();
    if(refusal){p.log("info",name+": "+refusal);return Promise.resolve();}
    const graphCurrent=captureIndependentLayerCreationGuardV2(()=>{
      const q=live.current,owner=q.exactV2.active(),state=owner?.controller.state();
      return {owner,view:q.documentStore.getKernelReadProjectionV2(),lease:q.exactV2.current(),phase:state?.phase,revision:state?.revision};
    });
    const {units, plane, valid} = capturePrimitiveAuthorityV2({...p,isDefaultLayerWritable:()=>live.current.isDefaultLayerWritable()&&graphCurrent()}, authorized);
    const boxPlane=primitiveBoxPlane(plane,p.readActivePreset?.(),p.isSingleLayout?.()??true);
    if(name==="Box"&&!raw.trim()&&!argsOnly&&!boxPlaneEquals(boxPlane,WORLD_TOP_CPLANE)){
      orientedBox.start({plane:boxPlane,rawPlane:plane,units,valid});
      return Promise.resolve();
    }
    return runExactAppPrimitiveV2({
      name, raw, units, plane, argsOnly, pickAllowed:true,
      operation:p.exactV2, eligible:p.exactEligible, id:() => uid("body"),
      canStart:() => !p.readSession() && !p.exactEditSubmitting(), valid,
      arm:(submit, valid) => p.armPrimitive(name, submit, valid),
      report(result) {
        if (result === "published") {p.markCommit(); p.log("result", "Created exact "+name+".");}
        else p.log("error",name+": "+result+".");
      },
    });
  }, [orientedBox,legacyCreationRefusal,captureLayerCreation]);
  const transformCPlane = (rawPlane:CPlaneState, preset?:CameraPreset, single=true) => {
    if (single && sameCPlane(rawPlane, WORLD_TOP_CPLANE)) {
      if (preset === "front" || preset === "back") return WORLD_FRONT_CPLANE;
      if (preset === "right" || preset === "left") return WORLD_RIGHT_CPLANE;
    }
    return rawPlane;
  };
  const frameForView = (requirePerspective:boolean) => {
    const owner = ports.exactV2.active(), lease = ports.exactV2.current();
    if (!owner || !lease || viewportInteractionProfile() !== "rhino" || (requirePerspective&&!ports.isPerspective()) || ports.isGrouped()) return;
    return {...lease, owner, cplane:ports.readPlane(), viewportGeneration:viewportInteractionGeneration()};
  };
  const frameForTransform = () => {
    const owner = ports.exactV2.active(), lease = ports.exactV2.current();
    const modelView = ports.isModelView ? ports.isModelView() : ports.isPerspective();
    if (!owner || !lease || viewportInteractionProfile() !== "rhino" || !modelView || ports.isGrouped()) return;
    const rawPlane = ports.readPlane();
    const cplane = transformCPlane(rawPlane, ports.readActivePreset?.(), ports.isSingleLayout?.() ?? true);
    return {...lease, owner, cplane, baseCPlane:rawPlane, viewportGeneration:viewportInteractionGeneration()};
  };
  const readFrame=()=>frameForView(true);
  const readTransform=(getFrame:()=>ReturnType<typeof frameForTransform>)=>{
    const frame=getFrame(),selection=ports.exactPicks.get();
    return frame&&ports.viewV2?{frame,selection,binding:ports.viewV2,units:ports.readUnits()}:undefined;
  };
  const point = {readSession:ports.readSession, setSession:ports.setSession, observe, report:ports.log};
  const execute: ExactLineToolPortsV2["execute"] = (lease, command,creation) => {
    const prepared=creation?.wrap(command,lease);
    if(prepared?.kind==="rejected")return Promise.resolve({kind:"rejected",code:"invalidLayer",message:prepared.reason});
    return live.current.exactV2.active()?.controller.execute(lease,prepared?.command??command) ?? Promise.resolve({kind:"rejected",code:"ownerUnavailable"});
  };
  const exactMove = useExactMoveAppToolV2({
    ...point, readFrame:frameForTransform,
    observe(fn) {const a=observe(fn), b=ports.exactPicks.subscribe(fn);return ()=>{a();b();};},
    read:()=>readTransform(frameForTransform),readExplicit:()=>readTransform(frameForTransform),
    executeCopies:(lease, sourceId, deltas) => ports.exactV2.active()?.controller.copyBodiesTranslated(lease,
      deltas.map(([x,y,z])=>({sourceId,newBodyId:uid("body"),displacement:{x,y,z}}))) ??
      Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    execute:(lease, command) => ports.exactV2.active()?.controller.execute(lease, command) ??
      Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
  });
  const exactLine = useExactLineAppToolV2({
    ...point, id:() => uid("curve"), execute,
    read(creation) {
      // Keep the raw CPlane stable across panes; the existing any-pane resolver
      // chooses the corresponding orthogonal work plane for each actual hit.
      const modelView=ports.isModelView?.()??ports.isPerspective();
      const unclipped=ports.isClippingActive?!ports.isClippingActive():ports.isPerspective();
      const frame = modelView&&unclipped?frameForView(false):undefined;
      return frame?.owner.controller.canSave() && (creation?creation.current():lineLayerReady()) ? {frame, units:ports.readUnits()} : undefined;
    },
  });
  const exactAngle = useExactAngleAppToolV2({
    ...point,
    read() {
      // Stable raw CPlane, with each actual hit resolved by its own pane.
      const modelView=ports.isModelView?.()??ports.isPerspective();
      const unclipped=ports.isClippingActive?!ports.isClippingActive():ports.isPerspective();
      const frame=modelView&&unclipped?frameForView(false):undefined;
      return frame?{frame}:undefined;
    },
    async measure(lease, intent, signal) {
      const owner = ports.exactV2.active(), result = await owner?.controller.queryMeasurement(lease, intent, signal);
      return owner === ports.exactV2.active() && result?.kind === "measurement" && result.measurement.kind === "angle"
        ? result.measurement.degrees : undefined;
    },
  });
  const exactOrganization=useExactOrganizationV2({
    view:()=>ports.documentStore.getKernelReadProjectionV2(),owner:()=>ports.exactV2.active()?.controller,
    session:()=>ports.documentStore.session,
    selection:()=>resolveExactBatchSelectionV2(ports.exactPicks.get(),ports.viewV2)?.targets.map(t=>t.id),
    hasSubSelection:()=>{const s=ports.exactPicks.get();return s.body?.intent==="subObject"||!!s.subObjects?.length;},
    sessionState:ports.readSession,present:ports.setSession,clear:ports.exactPicks.clear,
    report:ports.log,readLayer:ports.readLayer,layerExists:ports.layerExists,readPlane:ports.readPlane,
    readUnits:ports.readUnits,
    modelAllowed:()=>(ports.isModelView?.()??ports.isPerspective())&&!ports.isGrouped()&&!ports.exactEditSubmitting(),
    selectionAllowed:()=>(ports.isModelView?.()??ports.isPerspective())&&
      (ports.isClippingActive?!ports.isClippingActive():ports.isPerspective())&&!ports.isGrouped()&&!ports.exactEditSubmitting(),
    pickAllowed:()=>ports.isPerspective()&&!ports.isGrouped()&&!ports.exactEditSubmitting(),
  });
  return {exactContour, runExactPrimitiveV2, exactMove, exactLine, exactAngle, lineLayerReady, captureLayerCreation, exactOrganization};
}
