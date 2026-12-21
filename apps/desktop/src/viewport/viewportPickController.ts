import * as THREE from "three";
import type { CameraPreset } from "../types/blueprint";
import type { KernelReadDisplay, KernelViewportBinding, KernelViewportV2Binding } from "./kernelReadDisplay";
import type { InteractionProfile } from "./interactionProfile";
import type { MarqueeState } from "./marqueeSelect";
import { selectionMode } from "./selectionGesture";

export interface KernelPickPress {
  pane: CameraPreset;
  interactionProfile: InteractionProfile;
  sessionAtDown: unknown;
  ctrlKey: boolean;
  shiftKey: boolean;
  exactViewAtDown?: KernelViewportV2Binding["view"];
  kernelViewAtDown?: KernelViewportBinding["view"];
  pickReuse?: { cameraKey: string };
}

export interface KernelPickHost {
  exact?: KernelViewportV2Binding;
  legacy?: KernelViewportBinding;
  pane?: { camera: THREE.OrthographicCamera | THREE.PerspectiveCamera; target: THREE.Vector3 };
  display?: Pick<KernelReadDisplay, "pick" | "pickV2" | "pickExactCurveV2" | "ownsExactCurvePickV2"> | null;
  canvas?: EventTarget;
  interactive: unknown;
  transformSelection?: () => boolean;
  arraySelection?: (hits:ExactMarqueeHits<NonNullable<ReturnType<KernelViewportV2Binding["resolveBody"]>>,never>, mode:MarqueeMode)=>void;
  subDPostSelect: unknown;
  hasPreview: boolean;
  lockedCurves: readonly string[];
  lockedBodies: readonly string[];
  modelRayAt(x: number, y: number, pane: CameraPreset): THREE.Raycaster | null;
  ordinary(): THREE.Object3D[];
  paneHeight(): number;
  paneAtClient(x: number, y: number): CameraPreset | null;
  pickCameraKey(pane: CameraPreset): string;
  allows(kind: "curve" | "solid" | "subObject"): boolean;
}

/** True means the kernel display claimed the ray, not necessarily that it
 * authorized a topology pick. Claimed misses must not reach ordinary meshes. */
export function pickKernelAt(
  host: KernelPickHost,
  e: Pick<PointerEvent, "target" | "clientX" | "clientY" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">,
  down: KernelPickPress,
  intent: "body" | "subObject",
): boolean {
  const exact=host.exact;
  const bodySelection=host.arraySelection, transformSelection=host.transformSelection;
  const pane=host.pane,display=host.display;
  if(transformSelection && (intent!=="body"||!transformSelection()||down.sessionAtDown!==host.interactive||
      down.interactionProfile!=="rhino"||!bodySelection||!exact?.view.caches.length||exact.view!==down.exactViewAtDown||
      !pane||!display||host.subDPostSelect||e.altKey||e.target!==host.canvas||
      host.paneAtClient(e.clientX,e.clientY)!==down.pane||down.pickReuse?.cameraKey!==host.pickCameraKey(down.pane)))return true;
  const legacy=!bodySelection&&intent==="subObject"&&down.interactionProfile==="rhino"?host.legacy:undefined;
  if((!exact?.view.caches.length&&!exact?.view.curveCaches?.length&&!legacy?.view.caches.length)||!pane||!display||
      e.target!==host.canvas||(bodySelection ? down.sessionAtDown!==host.interactive : host.interactive||down.sessionAtDown)||
      host.subDPostSelect||e.altKey)return false;
  const ray=host.modelRayAt(e.clientX,e.clientY,down.pane);
  if(!ray)return !!transformSelection;
  if(bodySelection && intent!=="body")return true;
  const {camera,target}=pane,ordinary=host.ordinary();
  const h=host.paneHeight();
  const pixelWorld=camera instanceof THREE.OrthographicCamera
    ? (camera.top-camera.bottom)/camera.zoom/h
    : 2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom/h;
  const radius=intent==="body"?0:4*pixelWorld;
  const curve=exact?.curve;
  if(!bodySelection&&intent==="body"&&exact?.view.curveCaches?.length&&curve&&!down.ctrlKey&&!down.shiftKey&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey&&
      !host.hasPreview&&host.paneAtClient(e.clientX,e.clientY)===down.pane&&
      down.pickReuse?.cameraKey===host.pickCameraKey(down.pane)&&host.allows("curve")){
    const hit=display.pickExactCurveV2(exact.view,curve.readLease,ray,camera,ordinary,down.exactViewAtDown===exact.view,5*pixelWorld);
    const pick=hit?.pick;
    if(pick&&!host.lockedCurves.includes(pick.entityId)&&
        exact.mintCurveAuthority(pick,()=>display.ownsExactCurvePickV2(exact.view,curve.readLease,pick)))curve.picked(pick,hit.point);
    if(hit)return true;
  }
  const allowed=host.allows(intent==="body"?"solid":"subObject");
  const hit=exact&&display.pickV2(exact,ray,camera,ordinary,allowed&&down.exactViewAtDown===exact.view,radius);
  if(bodySelection){
    let body=hit?.pick && !host.lockedBodies.includes(hit.pick.bodyId) ? hit.pick : undefined;
    if(transformSelection&&body&&exact){
      const cache=exact.view.caches.find(item=>item.bodyId===body!.bodyId);
      // Keep the hit's surface evidence local: this command needs no face authority.
      body=cache?exact.resolveBody(cache):undefined;
    }
    const mode=down.shiftKey?"add":down.ctrlKey?"remove":"replace";
    bodySelection({bodies:body?[body]:[],curves:[]},mode);
    return true;
  }
  if(hit?.pick) {
    if(!host.lockedBodies.includes(hit.pick.bodyId))exact?.picked(hit.pick,intent,intent==="subObject"||down.shiftKey);
    else exact?.blocked?.();
    return true;
  }
  if(hit)exact?.blocked?.();
  const oldHit=legacy&&display.pick(legacy,ray,camera,ordinary,allowed&&down.kernelViewAtDown===legacy.view,radius);
  if(oldHit?.pick)legacy?.picked(oldHit.pick);
  return !!(hit||oldHit);
}

type MarqueePress = Pick<KernelPickPress, "pane" | "interactionProfile" | "shiftKey"> & {
  ctrlShift: boolean; selectionCtrlKey: boolean;
  marquee: boolean; startedOnEmpty: boolean; relX: number; relY: number; edgeRecords?: unknown;
};
type MarqueeMode = NonNullable<ReturnType<typeof selectionMode>>;
export type ExactMarqueeHits<Body = unknown, Curve = unknown> = { bodies: readonly Body[]; curves: readonly Curve[] };
type MarqueeHost<Edge, SubD, Body, Curve> = {
  rect(): { left: number; top: number };
  currentEdgeRecords: unknown;
  componentEligible: boolean;
  exactComponents?(area:MarqueeState,pane:CameraPreset):boolean|void;
  pickComponentEdges(area: MarqueeState, pane: CameraPreset): { physical: Edge[]; subd: SubD[] };
  computeMarqueeSelection(area: MarqueeState, pane: CameraPreset): string[];
  computeMarqueeCurveSelection(area: MarqueeState, pane: CameraPreset): string[];
  computeExactMarqueeSelection?(area: MarqueeState, pane: CameraPreset): ExactMarqueeHits<Body, Curve>;
  onEdges?(physical: Edge[], subd: SubD[]): void;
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
    if(host.exactComponents?.(area, down.pane))return;
    if(down.edgeRecords !== host.currentEdgeRecords || !host.onEdges || !host.componentEligible)return;
    const hits = host.pickComponentEdges(area, down.pane);
    if (hits.physical.length || hits.subd.length) host.onEdges?.(hits.physical, hits.subd);
    return;
  }
  const ids = host.computeMarqueeSelection(area, down.pane);
  const curveIds = host.computeMarqueeCurveSelection(area, down.pane);
  const exact = host.computeExactMarqueeSelection?.(area, down.pane);
  const exactCount = (exact?.bodies.length ?? 0) + (exact?.curves.length ?? 0);
  const mode = selectionMode({ shiftKey: down.shiftKey, ctrlKey: down.selectionCtrlKey }, ids.length + curveIds.length + exactCount > 0, down.interactionProfile);
  if (!mode) return;
  host.onMeshes?.(ids, mode);
  host.onCurves?.(curveIds, mode);
  if (exact && exactCount) host.onExactMarquee?.(exact, mode);
}
