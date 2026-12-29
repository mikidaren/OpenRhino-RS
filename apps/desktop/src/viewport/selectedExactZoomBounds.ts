import { Box3, Vector3 } from "three";
import type { KernelReadProjectionV2, KernelReadLeaseV2 } from "../app/kernelReadProjectionV2";
import type { Viewport3DProps } from "../components/Viewport3D";
import { committedWorldFitBounds } from "./committedWorldFitBounds";
import type { KernelReadDisplay } from "./kernelReadDisplay";

type PickState = Pick<Viewport3DProps,"exactSelectionV2"|"exactMarqueeSelectionV2"|"exactSelectionIntentV2"|
  "kernelViewportV2"|"hiddenMeshIds"|"hiddenCurveIds">;
type BoundsSource = Pick<KernelReadDisplay,"selectedBodyBoundsV2"|"isExactVisibleV2">&{nativeInstanceBoundsV2?:(id:string)=>Box3|null};

/** Only frame current, displayed whole-object picks. Camera reads are not edit
 * batches: there is no 256-object cap, and no write authority is minted. */
export function selectedExactZoomBounds(view:KernelReadProjectionV2|undefined,display:BoundsSource|null,picks:PickState) {
  if (!view || !display || picks.kernelViewportV2?.view!==view) return;
  const current=(p:KernelReadLeaseV2)=>p.documentId===view.documentId && p.revision===view.revision;
  const group=picks.exactMarqueeSelectionV2, singleBody=picks.exactSelectionV2, singleCurve=picks.kernelViewportV2.curve?.selected;
  const bodies=group?.bodies ?? (singleBody && picks.exactSelectionIntentV2==="body"?[singleBody]:[]);
  const curves=group?.curves ?? (singleCurve?[singleCurve]:[]), points=group?.points??[];
  const occurrences=group?.drawingOccurrences??[];
  if (!bodies.length && !curves.length && !points.length && !occurrences.length) return;
  const hiddenBodies=new Set(picks.hiddenMeshIds), hiddenCurves=new Set(picks.hiddenCurveIds);
  const result=new Box3();
  for (const occ of occurrences) {
    const bounds=display.nativeInstanceBoundsV2?.(occ);
    if (bounds) result.union(bounds);
  }
  for (const pick of bodies) {
    if (!current(pick) || hiddenBodies.has(pick.bodyId)) continue;
    const bounds=display.selectedBodyBoundsV2(view,pick.bodyId);
    if (bounds) result.union(bounds);
  }
  if (curves.length) {
    const ids=new Set(curves.filter(current).map(p=>p.entityId));
    const chosen=view.curveCaches?.filter(c=>ids.has(c.entityId) && !hiddenCurves.has(c.entityId) &&
      display.isExactVisibleV2(view,c.entityId));
    const bounds=chosen && committedWorldFitBounds(chosen);
    if (bounds) result.union(bounds);
  }
  if (points.length) {
    const ids=new Set(points.filter(current).map(p=>p.entityId));
    for (const {entityId,point} of view.pointCaches??[]) {
      if (ids.has(entityId) && !hiddenCurves.has(entityId) && display.isExactVisibleV2(view,entityId))
        result.expandByPoint(new Vector3(point.x,point.y,point.z));
    }
  }
  return result.isEmpty()?undefined:result;
}
