/** Strict, private import proof whitelist. No UI preferences are changed. */
import type { PackedSnapLease } from "./packedEndMidSnap";
import type { CurveData } from "../types/blueprint";
import { MAX_PACKED_CAD_LINES,MIN_PACKED_CAD_LINES } from "./packedCadWorkerCore";

export function packedCadProofImport(
  filename:string,breakdown:Readonly<Record<string,number|undefined>>,
  imported:{curves:readonly CurveData[];meshes:readonly unknown[];annotations:readonly unknown[]},
):boolean {
  const active=Object.keys(breakdown).filter(kind=>(breakdown[kind]??0)>0);
  return /\.dxf$/i.test(filename)&&active.length===1&&active[0]==="LINE"&&
    !imported.meshes.length&&!imported.annotations.length&&
    imported.curves.length>=MIN_PACKED_CAD_LINES&&imported.curves.length<=MAX_PACKED_CAD_LINES&&
    imported.curves.every(c=>!!c.id&&c.kind==="Line"&&!c.closed&&c.points.length===2);
}

export interface PackedViewportCadLease extends PackedSnapLease {
  readonly curves: readonly CurveData[];
}

/** The ordinary document revision also ticks on SelNone/SelAll. Lease only
 * the actual immutable curve collection and hidden-ID snapshot so selecting
 * and navigating never force a packed rebuild. */
export function createPackedViewportCadLeases() {
  let current:PackedViewportCadLease|undefined;
  return (session:object,curves:readonly CurveData[],visibility:object):PackedViewportCadLease=>{
    if(current&&current.session===session&&current.curves===curves&&current.visibility===visibility)return current;
    const sameSession=current?.session===session;
    current=Object.freeze({
      session,curves,visibility,
      geometryRevision:sameSession ? current!.geometryRevision+Number(current!.curves!==curves):0,
      visibilityRevision:sameSession ? current!.visibilityRevision+Number(current!.visibility!==visibility):0,
    });
    return current;
  };
}
