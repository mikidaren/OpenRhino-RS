import type { Vec3 } from "../../types/blueprint";
import type { InteractionProfile } from "../../viewport/interactionProfile";
import { rectangleInsetGeometry } from "../../core/geometry/rectangleInsetPull";

type Geometry = NonNullable<ReturnType<typeof rectangleInsetGeometry>>;
type Operation = "offset" | "centerPull";
export interface RectangleRegionTarget<Owner> {
  /** Immutable current authority object, not a newly built adapter record. */
  owner: Owner;
  meshId: string;
  corners: readonly Vec3[];
  inset?: number;
  height?: number;
  sourceRegionId: string;
  centerRegionId?: string;
  /** Set by the host from the same current mesh, layer and document revision. */
  editable: boolean;
}

type Scope = {
  profile: InteractionProfile;
  session: object;
  revision: number;
  busy: boolean;
  registry: object | null;
  /** Stable for one projection/clipping/pointer-owner context. Replacing it
   * irrevocably invalidates a picked operation even if the scene is unchanged. */
  viewLease: object;
};
export interface RectangleRegionToolHost<Owner> {
  scope(): Scope;
  target(meshId: string): RectangleRegionTarget<Owner> | undefined;
  /** Publish geometry + its persisted authority together, through one recorded transaction.
   * No history checkpoint or temporary scene object may be created during preview. */
  commit(edit: { operation: Operation; owner: Owner; meshId: string; inset: number; height: number; geometry: Geometry }): boolean;
}
type Receipt = Readonly<{ geometry: Geometry; amount: number }>;
function freezeGeometry(g: Geometry) {
  for(const values of [g.positions,g.normals,g.edges]) {
    for(const p of values) Object.freeze(p);
    Object.freeze(values);
  }
  Object.freeze(g.indices);
  Object.freeze(g.triangleRegions.ring);
  Object.freeze(g.triangleRegions.center);
  for(const pair of g.triangleRegions.walls) Object.freeze(pair);
  Object.freeze(g.triangleRegions.walls);
  Object.freeze(g.triangleRegions);
  return Object.freeze(g);
}

export function armSketchRectangleRegionTool<Owner extends object>(
  operation: Operation, host: RectangleRegionToolHost<Owner>,
) {
  const start = {...host.scope()};
  const eligible = (s: Scope) => s.profile === "sketchup" && !s.busy && s.registry === null
    && s.session === start.session && s.revision === start.revision && s.viewLease === start.viewLease;
  if (!eligible(start)) return;
  let closed=false, target: RectangleRegionTarget<Owner>|undefined;
  let staged: Receipt|undefined, rendered: Receipt|undefined;
  function cancel() {
    closed=true;
    target=staged=rendered=undefined;
  }
  function current() {
    if(closed) return false;
    if(!eligible(host.scope())) {
      cancel();
      return false;
    }
    if(target) {
      const t=host.target(target.meshId);
      if(!t?.editable || t.owner!==target.owner || t.sourceRegionId!==target.sourceRegionId || t.centerRegionId!==target.centerRegionId ||
          t.inset!==target.inset || t.height!==target.height) {
        cancel();
        return false;
      }
    }
    return true;
  }
  function select(meshId: string, region: { kind: "source"|"center"|"ring"|"wall"; id: string }) {
    if(!current()||target) return "unavailable";
    const next=host.target(meshId);
    if(!next?.editable || next.meshId!==meshId) return "unsupported-owner";
    if(operation==="offset") {
      if(region.kind!=="source" || region.id!==next.sourceRegionId || next.inset!==undefined) return "unsupported-region";
    } else {
      if(region.kind==="ring" || region.kind==="wall") return "unsupported-region";
      if(region.kind!=="center" || !next.centerRegionId || next.centerRegionId!==region.id ||
          next.inset===undefined) return "unsupported-owner";
      if ((next.height??0)!==0) return "unsupported-region";
    }
    target=next;
    return "selected";
  }
  function preview(amount: number): Receipt|undefined {
    if(!current()||!target) return;
    staged=rendered=undefined;
    // This pilot permits one signed lift of a certified flat center.
    const height=operation==="offset"?0:amount;
    if(amount===0 || !Number.isFinite(amount)) return;
    const geometry=rectangleInsetGeometry(target.corners,operation==="offset"?amount:target.inset!,height);
    if(!geometry) return;
    staged=Object.freeze({ geometry:freezeGeometry(geometry), amount });
    return staged;
  }
  function markRendered(receipt: Receipt): boolean {
    if(!current() || !staged || staged!==receipt) return false;
    rendered=receipt;
    return true;
  }
  function confirm(receipt: Receipt): boolean {
    if(!current() || !target || receipt!==rendered) return false;
    const {owner,meshId}=target;
    const inset=operation==="offset"?receipt.amount:target.inset!;
    const height=operation==="offset"?0:receipt.amount;
    cancel(); // One-shot before crossing into the store.
    return host.commit({operation,owner,meshId,inset,height,geometry:receipt.geometry});
  }
  return { select,preview,markRendered,confirm,cancel,get phase() {
    return !current()?"closed":!target?"pick":rendered?"confirm":"preview";
  } };
}
