import type { ExactV2PickSelection } from "./exactAppSessionV2";
import type { KernelDisplayPickV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { ExactCurvePickV2 } from "../viewport/kernelReadDisplay";

export type ExactPickGroupV2 = Readonly<{
  bodies: readonly KernelDisplayPickV2[];
  curves: readonly ExactCurvePickV2[];
}>;
export type ExactPickModeV2 = "replace" | "add" | "remove" | "toggle";
type Snapshot = Readonly<{
  view?: KernelReadProjectionV2;
  body?: ExactV2PickSelection;
  curve?: ExactCurvePickV2;
  group?: ExactPickGroupV2;
  subObjects?:readonly KernelDisplayPickV2[];
}>;
const empty: Snapshot = Object.freeze({});

/** Retain the actual proof objects, never reconstruct a pick from an entity ID.
 * A multi-object marquee has presentation authority but no single-object edit target. */
export function createExactInteractionSelectionV2() {
  let state = empty;
  const listeners = new Set<() => void>();
  const publish = (next: Snapshot) => {
    if (next === state) return;
    state = next;
    for (const listener of listeners) listener();
  };
  const groupEdit = <T>(before: readonly T[], hits: readonly T[], id: (p: T) => string, mode: ExactPickModeV2) => {
    const map = new Map((mode === "replace" ? [] : before).map(p => [id(p), p]));
    for (const [key, hit] of new Map(hits.map(p => [id(p), p]))) {
      if (mode === "remove" || (mode === "toggle" && map.has(key))) map.delete(key);
      else map.set(key, hit);
    }
    return [...map.values()];
  };
  return {
    get: () => state,
    subscribe(listener: () => void) { listeners.add(listener); return () => {listeners.delete(listener);}; },
    clear: () => publish(empty),
    body: (view: KernelReadProjectionV2, selection: ExactV2PickSelection) => publish({view,body:selection}),
    curve: (view: KernelReadProjectionV2, pick: ExactCurvePickV2) => publish({view,curve:pick}),
    components(view:KernelReadProjectionV2,hits:readonly KernelDisplayPickV2[]) {
      if(!hits.length)return;
      const last=state.view===view?state:empty;
      const picks=groupEdit(last.subObjects??(last.body?.intent==="subObject"?[last.body.pick]:[]),
        hits,p=>JSON.stringify([p.bodyId,p.kind,p.id]),"add");
      publish(picks.length===1?{view,body:{intent:"subObject",pick:picks[0]}}:{view,subObjects:picks});
    },
    marquee(view: KernelReadProjectionV2, hits: ExactPickGroupV2, mode: ExactPickModeV2) {
      if (mode !== "replace" && !hits.bodies.length && !hits.curves.length) return;
      const last = state.view === view ? state : empty;
      const bodies = groupEdit(last.group?.bodies ?? (last.body?.intent === "body" ? [last.body.pick] : []),
        hits.bodies,p=>p.bodyId,mode);
      const curves = groupEdit(last.group?.curves ?? (last.curve ? [last.curve] : []),hits.curves,p=>p.entityId,mode);
      const count = bodies.length + curves.length;
      publish(!count ? empty : count > 1 ? {view,group:{bodies,curves}}
        : bodies.length ? {view,body:{intent:"body",pick:bodies[0]}} : {view,curve:curves[0]});
    },
  };
}

export function exactDeleteTargetV2(state: Snapshot, current: KernelReadProjectionV2,
    owns: (pick: KernelDisplayPickV2) => boolean, ownsCurve:(pick:ExactCurvePickV2)=>boolean) {
  if (state.view !== current || current.documentGraph?.status === "unavailable") return;
  const candidate = state.body?.pick ?? state.curve;
  if (!candidate || candidate.documentId !== current.documentId || candidate.revision !== current.revision) return;
  if (candidate.kind === "curve") return ownsCurve(candidate) && candidate.entityId.trim() &&
    current.curveCaches?.some(c => c.entityId === candidate.entityId) ? candidate.entityId : undefined;
  return state.body?.intent === "body" && owns(candidate) && candidate.bodyId.trim() ? candidate.bodyId : undefined;
}
