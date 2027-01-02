import * as THREE from "three";
import {exactGroupEntityIdsV2} from "../app/exactGroupEditV2";
import type { CameraPreset, InteractiveSessionState } from "../types/blueprint";
import type { ExactMarqueeSelectionV2, KernelReadDisplay, KernelViewportBinding, KernelViewportV2Binding } from "./kernelReadDisplay";
import type { InteractionProfile } from "./interactionProfile";
import type { MarqueeState } from "./marqueeSelect";
import { selectionMode } from "./selectionGesture";

export interface KernelPickPress {
  pane: CameraPreset;
  interactionProfile: InteractionProfile;
  sessionAtDown: unknown;
  ctrlKey: boolean;
  selectionCtrlKey?: boolean;
  shiftKey: boolean;
  exactViewAtDown?: KernelViewportV2Binding["view"];
  kernelViewAtDown?: KernelViewportBinding["view"];
  pickReuse?: { cameraKey: string };
}

export interface KernelPickHost {
  exact?: KernelViewportV2Binding;
  legacy?: KernelViewportBinding;
  pane?: { camera: THREE.OrthographicCamera | THREE.PerspectiveCamera; target: THREE.Vector3 };
  display?: Pick<KernelReadDisplay, "pick" | "pickV2" | "pickExactCurveV2" | "ownsExactCurvePickV2"> & Partial<Pick<KernelReadDisplay,"pointDisplay"|"pickPointV2"|"clippedRootPickingV2"|"pickClippedRootV2">> | null;
  canvas?: EventTarget;
  interactive: unknown;
  componentSelection?:()=>boolean;
  batchSelection?: {current:()=>boolean;publish:(hits:ExactMarqueeSelectionV2,mode:MarqueeMode)=>void};
  wholeSelection?:(hits:ExactMarqueeSelectionV2,mode:MarqueeMode)=>void;
  expandGroups?:(hits:ExactMarqueeSelectionV2,allowBody:(id:string)=>boolean,allowCurve:(id:string)=>boolean)=>ExactMarqueeSelectionV2;
  subDPostSelect: unknown;
  hasPreview: boolean;
  lockedCurves: readonly string[];
  lockedBodies: readonly string[];
  modelRayAt(x: number, y: number, pane: CameraPreset): THREE.Raycaster | null;
  ordinary(): THREE.Object3D[];
  paneHeight(): number;
  paneAtClient(x: number, y: number): CameraPreset | null;
  pickCameraKey(pane: CameraPreset): string;
  allows(kind: "point" | "curve" | "solid" | "subObject"): boolean;
}

export function exclusiveComponentPick(binding:KernelViewportV2Binding|undefined) {
  return binding?.componentPicking==="edge"||binding?.exclusiveComponentPicking===true;
}
export const COMMAND_EDGE_PICK_PX=9;

/** Later command steps use point capture, not this whole-object selection lease. */
export function exactBatchPostSelectV2(session:InteractiveSessionState|null|undefined) {
  const array=session?.exactArray;
  return session?.exactTransformPostSelect??(array?.accept?()=>array.alive():undefined);
}

/** True means the kernel display claimed the ray, not necessarily that it
 * authorized a topology pick. Claimed misses must not reach ordinary meshes. */
export function pickKernelAt(
  host: KernelPickHost,
  e: Pick<PointerEvent, "target" | "clientX" | "clientY" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">,
  down: KernelPickPress,
  intent: "body" | "subObject",
): boolean {
  const exact=host.exact,exclusive=exclusiveComponentPick(exact);
  const batch=host.batchSelection,component=host.componentSelection,pane=host.pane,display=host.display;
  const samePane=host.paneAtClient(e.clientX,e.clientY)===down.pane&&
    down.pickReuse?.cameraKey===host.pickCameraKey(down.pane);
  if(batch&&(intent!=="body"||!batch.current()||down.sessionAtDown!==host.interactive||
      !exact||exact.view!==down.exactViewAtDown||!pane||!display||host.subDPostSelect||!samePane||
      (e.altKey&&!(down.interactionProfile==="sketchup"&&down.selectionCtrlKey))||e.target!==host.canvas))return true;
  if(component&&(!component()||down.sessionAtDown!==host.interactive||!exact?.componentPicking||
      exact.view!==down.exactViewAtDown||!samePane))return true;
  const legacy=!batch&&!component&&!exclusive&&intent==="subObject"&&down.interactionProfile==="rhino"?host.legacy:undefined;
  const clippedRoots=!!display?.clippedRootPickingV2?.();
  if((!exact?.view.caches.length&&!exact?.view.curveCaches?.length&&!exact?.view.pointCaches?.length&&!legacy?.view.caches.length&& !clippedRoots)||!pane||!display||
      e.target!==host.canvas||(!batch&&!component&&(host.interactive||down.sessionAtDown))||
      host.subDPostSelect||(e.altKey&&!(down.interactionProfile==="sketchup"&&down.selectionCtrlKey)))return !!(batch||exclusive);
  const ray=host.modelRayAt(e.clientX,e.clientY,down.pane);
  if(!ray)return !!(batch||exclusive);
  const {camera,target}=pane,ordinary=host.ordinary();
  const h=host.paneHeight();
  const pixelWorld=camera instanceof THREE.OrthographicCamera
    ? (camera.top-camera.bottom)/camera.zoom/h
    : 2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom/h;
  const pencilPick=down.interactionProfile==="sketchup"&&intent==="body"&&!host.hasPreview&&
    !down.ctrlKey&&!down.shiftKey&&host.allows("subObject");
  const radius=(intent==="body"&&!pencilPick&&!exclusive)||exact?.componentPicking==="face"?0:(exclusive?COMMAND_EDGE_PICK_PX:4)*pixelWorld;
  // Idle Rhino modifiers edit the same whole-object selection as marquee.
  // Keep ordinary clicks (and subobject/feature pick callbacks) independent.
  const selectCtrl=down.selectionCtrlKey??down.ctrlKey;
  const selectKeys={shiftKey:down.shiftKey,ctrlKey:selectCtrl};
  const hasModify=down.interactionProfile==="sketchup"?(selectCtrl||down.shiftKey):(selectCtrl!==down.shiftKey);
  const modifiedSelection=!component&&!exclusive&&intent==="body"&&hasModify&&!host.hasPreview
    ?host.wholeSelection:undefined;
  const publish=batch?.publish??(samePane&&exact?.view===down.exactViewAtDown?modifiedSelection:undefined);
  // Section-plane clicks use a separate root receipt, never the component
  // pick's geometry authority. Explicit Ctrl+Shift and active feature picks
  // remain on their established (clipped-guarded) path.
  if(clippedRoots&&exact&&intent==="body"&&!component&&!exclusive&&!host.hasPreview&&samePane&&
      exact.view===down.exactViewAtDown&&display.pickClippedRootV2&&(publish??host.wholeSelection)){
    const hit=display.pickClippedRootV2(exact,ray,camera,ordinary,pixelWorld,h,
      id=>host.allows("solid")&&!host.lockedBodies.includes(id),
      id=>host.allows("curve")&&!host.lockedCurves.includes(id),
      id=>host.allows("point")&&!host.lockedCurves.includes(id));
    if(!hit)return !!batch;
    const mode=selectionMode(selectKeys,!!hit.pick,down.interactionProfile);
    if(hit.pick&&mode)(publish??host.wholeSelection)?.(hit.pick,mode);
    else exact.blocked?.();
    return true;
  }
  const curve=exact?.curve;
  const expand=(hits:ExactMarqueeSelectionV2)=>
    host.expandGroups?.(hits,id=>!host.lockedBodies.includes(id),id=>!host.lockedCurves.includes(id))??hits;
  const count=(hits:ExactMarqueeSelectionV2)=>hits.bodies.length+hits.curves.length+(hits.points?.length??0);
  if(!component&&!exclusive&&intent==="body"&&exact?.view.pointCaches?.length&&curve&&samePane&&exact.view===down.exactViewAtDown&&
      (publish||(!host.hasPreview&&!e.ctrlKey&&!e.shiftKey&&!e.metaKey))){
    const hit=display.pickPointV2?.(exact.view,curve.readLease,ray,camera,ordinary,5*pixelWorld);
    if(hit){
      const p=hit.pick;
      if(p&&host.allows("point")&&!host.lockedCurves.includes(p.entityId)&&
         exact.mintPointAuthority(p,()=>display.pointDisplay?.owns(p,exact.view,curve.readLease)===true)){
        (publish??host.wholeSelection)?.(expand({bodies:[],curves:[],points:[p]}),publish?selectionMode(selectKeys,true,down.interactionProfile)!:"replace");
      }else exact.blocked?.();
      return true;
    }
  }
  if(!component&&!exclusive&&intent==="body"&&exact?.view.curveCaches?.length&&curve&&samePane&&host.allows("curve")&&
      (publish||(!host.hasPreview&&!down.ctrlKey&&!down.shiftKey&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey))){
    const EXACT_CURVE_PICK_PX=8;
    const hit=display.pickExactCurveV2(exact.view,curve.readLease,ray,camera,ordinary,down.exactViewAtDown===exact.view,
      EXACT_CURVE_PICK_PX*pixelWorld,{px:EXACT_CURVE_PICK_PX,paneHeight:h});
    if(hit&&!(batch&&hit.surfaceTie)){
      const pick=hit.pick;
      if(pick&&!host.lockedCurves.includes(pick.entityId)&&
          exact.mintCurveAuthority(pick,()=>display.ownsExactCurvePickV2(exact.view,curve.readLease,pick))){
        const hits=expand({bodies:[],curves:[pick]});
        if(publish)publish(hits,selectionMode(selectKeys,true,down.interactionProfile)!);
        else if(count(hits)>1)curve.picked(pick,hit.point,hits);
        else if(count(hits))curve.picked(pick,hit.point);
        else exact.blocked?.();
      }
      return true;
    }
  }
  const allowed=exclusive||host.allows(intent==="body"&&!component?"solid":"subObject");
  const hit=exact&&display.pickV2(exact,ray,camera,ordinary,allowed&&samePane&&down.exactViewAtDown===exact.view,radius,pencilPick,exclusive&&exact.componentPicking==="edge"?{px:COMMAND_EDGE_PICK_PX,paneHeight:h}:undefined);
  // A stale press on exact geometry consumes the gesture but must not
  // publish (or clear) a selection, or fall through to a legacy edit.
  if(hit&&!samePane)return true;
  if(publish){
    const id=hit?.pick?.bodyId,cache=exact?.view.caches.find(item=>item.bodyId===id);
    const body=cache&&id&&!host.lockedBodies.includes(id)?exact?.resolveBody(cache,undefined,hit?.pick,down.pane):undefined;
    const mode=selectionMode(selectKeys,!!body,down.interactionProfile);
    if(mode&&(body||!hit))publish(expand({bodies:body?[body]:[],curves:[]}),mode);
    return !!(batch||hit);
  }
  if(modifiedSelection)return !!hit;
  if(hit?.pick&&exact) {
    const pick=hit.pick, scope=exact.groupEdit?.current(exact.view);
    if(host.lockedBodies.includes(pick.bodyId)||(scope&&!exactGroupEntityIdsV2(exact.view,[pick.bodyId],scope).length))exact.blocked?.();
    else if(!component&&pencilPick&&(pick.kind==="edge"||pick.kind==="vertex"||
      (pick.kind==="face"&&exact.view.caches.some(c=>c.bodyId===pick.bodyId&&
        (c.insertFaceIds?.includes(pick.id)||c.panelFaceIds?.includes(pick.id)))))&&
      exactGroupEntityIdsV2(exact.view,[pick.bodyId],scope).length===1)exact.picked(pick,"subObject");
    else if(intent==="subObject"||component||exclusive){
      if(exact.componentPicking&&exact.pickedComponents){
        if(pick.kind===exact.componentPicking)exact.pickedComponents([pick],selectCtrl&&!down.shiftKey?"remove":"add");
      }else exact.picked(pick,intent,true);
    }
    else {
      const hits=expand({bodies:[pick],curves:[]});
      if(count(hits)>1)exact.picked(pick,intent,down.shiftKey,hits);
      else if(count(hits))exact.picked(pick,intent,down.shiftKey);
      else exact.blocked?.();
    }
    return true;
  }
  if(hit)exact?.blocked?.();
  const oldHit=legacy&&display.pick(legacy,ray,camera,ordinary,allowed&&down.kernelViewAtDown===legacy.view,radius);
  if(oldHit?.pick)legacy?.picked(oldHit.pick);
  return !!(hit||oldHit||component||exclusive);
}

type MarqueePress = Pick<KernelPickPress, "pane" | "interactionProfile" | "shiftKey"> & {
  ctrlShift: boolean; selectionCtrlKey: boolean;
  marquee: boolean; startedOnEmpty: boolean; relX: number; relY: number; edgeRecords?: unknown;
};
type MarqueeMode = NonNullable<ReturnType<typeof selectionMode>>;
export type ExactMarqueeHits<Body = unknown, Curve = unknown> = { bodies: readonly Body[]; curves: readonly Curve[]; points?:ExactMarqueeSelectionV2["points"]; drawingOccurrences?:readonly string[] };
type MarqueeHost<Edge, SubD, Body, Curve> = {
  rect(): { left: number; top: number };
  currentEdgeRecords: unknown;
  componentEligible: boolean;
  exactOnly?:boolean;
  exactComponents?(area:MarqueeState,pane:CameraPreset):boolean|void;
  pickComponentEdges(area: MarqueeState, pane: CameraPreset): { physical: Edge[]; subd: SubD[] };
  computeMarqueeSelection(area: MarqueeState, pane: CameraPreset): string[];
  computeMarqueeCurveSelection(area: MarqueeState, pane: CameraPreset): string[];
  computeExactMarqueeSelection?(area: MarqueeState, pane: CameraPreset): ExactMarqueeHits<Body, Curve>;
  onEdges?(physical: Edge[], subd: SubD[]): void;
  computeAssetMarqueeSelection?(area:MarqueeState,pane:CameraPreset):string[];
  onAssets?(ids:string[],mode:MarqueeMode):void;
  onMeshes?(ids: string[], mode: MarqueeMode): void;
  onCurves?(ids: string[], mode: MarqueeMode): void;
  onExactMarquee?(hits: ExactMarqueeHits<Body, Curve>, mode: MarqueeMode): void;
};

/** The canvas owns capture/cancellation. This consumes only the released
 * marquee, and the component chord can never fall through to whole objects. */
export function publishMarqueeSelection<Edge, SubD, Body = unknown, Curve = unknown>(
  down: MarqueePress,
  e: Pick<PointerEvent, "clientX" | "clientY">,
  host: MarqueeHost<Edge, SubD, Body, Curve>,
) {
  if (!down.marquee) return;
  if (!down.ctrlShift && !down.startedOnEmpty) return;
  const rect = host.rect();
  const area = { startX: down.relX, startY: down.relY, curX: e.clientX - rect.left, curY: e.clientY - rect.top };
  if (down.ctrlShift) {
    if(host.exactOnly)return;
    if(host.exactComponents?.(area, down.pane))return;
    if(down.edgeRecords !== host.currentEdgeRecords || !host.onEdges || !host.componentEligible)return;
    const hits = host.pickComponentEdges(area, down.pane);
    if (hits.physical.length || hits.subd.length) host.onEdges?.(hits.physical, hits.subd);
    return;
  }
  if(host.exactOnly){
    const exact=host.computeExactMarqueeSelection?.(area,down.pane);
    if(!exact)return;
    const mode=selectionMode({shiftKey:down.shiftKey,ctrlKey:down.selectionCtrlKey},!!(exact.bodies.length+exact.curves.length+(exact.points?.length??0)),down.interactionProfile);
    if(mode)host.onExactMarquee?.(exact,mode);
    return;
  }
  const assets=host.computeAssetMarqueeSelection?.(area,down.pane)??[];
  const ids = host.computeMarqueeSelection(area, down.pane);
  const curveIds = host.computeMarqueeCurveSelection(area, down.pane);
  const exact = host.computeExactMarqueeSelection?.(area, down.pane);
  const exactCount = (exact?.bodies.length ?? 0) + (exact?.curves.length ?? 0) + (exact?.points?.length??0) + (exact?.drawingOccurrences?.length??0);
  const mode = selectionMode({ shiftKey: down.shiftKey, ctrlKey: down.selectionCtrlKey }, ids.length + curveIds.length + exactCount + assets.length > 0, down.interactionProfile);
  if (!mode) return;
  host.onMeshes?.(ids, mode);
  host.onCurves?.(curveIds, mode);
  if (exact && exactCount) host.onExactMarquee?.(exact, mode);
  host.onAssets?.(assets,mode);
}
