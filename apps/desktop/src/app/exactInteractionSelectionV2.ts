import type { ExactV2PickSelection } from "./exactAppSessionV2";
import type { KernelDisplayPickV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { ExactPointPickV2 } from "../viewport/exactPointResidentsV2";
import type { ExactCurvePickV2 } from "../viewport/kernelReadDisplay";
import {createExactInteractionRefV2} from "./exactPreviewAuthorityV2";

export type ExactPickGroupV2 = Readonly<{
  points?:readonly ExactPointPickV2[];
  drawingOccurrences?:readonly string[];
  drawingOccurrenceProof?:()=>boolean;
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
  /** Never participates in authoring targets or selection proofs. */
  drawingOccurrences?:readonly string[];
  /** Renderer command root proof remains current across clipping edits only until its own epoch expires. */
  drawingOccurrenceProof?:()=>boolean;
}>;
const empty: Snapshot = Object.freeze({});
export function ownsExactOrganizationOccurrencesV2(snapshot:Snapshot,clipped:boolean):boolean{
  return !snapshot.drawingOccurrences?.length|| (snapshot.drawingOccurrenceProof?snapshot.drawingOccurrenceProof():!clipped);
}

/** Retain the actual proof objects, never reconstruct a pick from an entity ID.
 * A marquee retains explicit whole-object targets; it cannot authorize a subobject edit. */
export function createExactInteractionSelectionV2() {
  const state = createExactInteractionRefV2(empty);
  const listeners = new Set<() => void>();
  type Proof=()=>boolean;
  // Retain only source receipts of currently selected occurrences, never
  // a recursive history of add/remove operations. The weak keys do not
  // retain retired selection snapshots or aggregate proof wrappers.
  const occurrenceSources=new WeakMap<Snapshot,ReadonlyMap<string,Proof>>();
  const aggregateSources=new WeakMap<Proof,ReadonlyMap<string,Proof>>();
  const publish = (next: Snapshot) => {
    if (next === state.current) return;
    state.current = next;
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
    get: () => state.current,
    get version(){return state.version;},
    subscribe(listener: () => void) { listeners.add(listener); return () => {listeners.delete(listener);}; },
    clear: () => publish(empty),
    body: (view: KernelReadProjectionV2, selection: ExactV2PickSelection) => publish({view,body:selection}),
    curve: (view: KernelReadProjectionV2, pick: ExactCurvePickV2) => publish({view,curve:pick}),
    components(view:KernelReadProjectionV2,hits:readonly KernelDisplayPickV2[],mode:ExactPickModeV2="add") {
      if(!hits.length&&mode!=="replace")return;
      const last=state.current.view===view?state.current:empty;
      const prior=last.subObjects??(last.body?.intent==="subObject"?
        [...(last.body.previous?[last.body.previous]:[]),last.body.pick]:[]);
      const picks=groupEdit(prior,hits,p=>JSON.stringify([p.bodyId,p.kind,p.id]),mode);
      publish(picks.length===0?empty:picks.length===1?{view,body:{intent:"subObject",pick:picks[0]}}:
        picks.length===2&&picks.every(p=>p.kind==="face")?{view,body:{intent:"subObject",pick:picks[1]!,previous:picks[0]}}:{view,subObjects:picks});
    },
    solidFeature(view:KernelReadProjectionV2,bodies:readonly KernelDisplayPickV2[],subObjects:readonly KernelDisplayPickV2[]){
      if(!bodies.length&&!subObjects.length){publish(empty);return;}
      if(!subObjects.length&&bodies.length===1){publish({view,body:{intent:"body",pick:bodies[0]!}});return;}
      if(!bodies.length&&subObjects.length===1){publish({view,body:{intent:"subObject",pick:subObjects[0]!}});return;}
      publish({view,...(bodies.length?{group:{bodies,curves:[]}}:{}),...(subObjects.length?{subObjects}:{})});
    },
    marquee(view: KernelReadProjectionV2, hits: ExactPickGroupV2, mode: ExactPickModeV2) {
      if (mode !== "replace" && !hits.bodies.length && !hits.curves.length && !hits.points?.length && !hits.drawingOccurrences?.length) return;
      const last = state.current.view === view ? state.current : empty;
      const beforeBodies=last.group?.bodies??(last.body?.intent==="body"?[last.body.pick]:[]);
      const beforeCurves=last.group?.curves??(last.curve?[last.curve]:[]);
      const bodies=groupEdit(beforeBodies,hits.bodies,p=>p.bodyId,mode);
      const curves=groupEdit(beforeCurves,hits.curves,p=>p.entityId,mode);
      const beforePoints=last.group?.points??[];
      const points=groupEdit(beforePoints,hits.points??[],p=>p.entityId,mode);
      const priorOccurrences=last.drawingOccurrences??[];
      const drawingOccurrences=groupEdit(priorOccurrences,hits.drawingOccurrences??[],id=>id,mode);
      if(mode==="remove"&&points.length===beforePoints.length&&bodies.length===beforeBodies.length&&curves.length===beforeCurves.length&&drawingOccurrences.length===priorOccurrences.length)return;
      const count = bodies.length + curves.length + points.length;
      const editable:Snapshot=!count ? empty : (count > 1 || points.length) ? {view,group:{bodies,curves,...(points.length?{points}:{})}}
        : bodies.length ? {view,body:{intent:"body",pick:bodies[0]}} : {view,curve:curves[0]};
      // A renderer receipt may cover one or several occurrence IDs. Keep the
      // original source receipt for each retained ID, discard removed IDs, and
      // combine the distinct source proofs flatly. An unproven occurrence
      // never gains authority from a different incoming or retained ID.
      const incoming=new Set(hits.drawingOccurrences??[]),newProof=hits.drawingOccurrenceProof;
      const priorSources=occurrenceSources.get(last),incomingSources=newProof&&aggregateSources.get(newProof);
      const sources=new Map<string,Proof>();
      for(const id of drawingOccurrences){
        const fresh=mode!=="remove"&&incoming.has(id)&&newProof?
          (incomingSources?incomingSources.get(id):newProof):undefined;
        const proof=fresh??(mode!=="replace"?priorSources?.get(id):undefined);
        if(proof)sources.set(id,proof);
      }
      let drawingOccurrenceProof:Proof|undefined;
      if(drawingOccurrences.length&&sources.size===drawingOccurrences.length){
        const unique=new Set(sources.values());
        if(unique.size===1)drawingOccurrenceProof=unique.values().next().value;
        else if(last.drawingOccurrenceProof&&priorSources?.size===sources.size&&
            [...sources].every(([id,p])=>priorSources.get(id)===p))drawingOccurrenceProof=last.drawingOccurrenceProof;
        else {
          const proofs=[...unique];drawingOccurrenceProof=()=>proofs.every(p=>p());
          aggregateSources.set(drawingOccurrenceProof,sources);
        }
      }
      if(drawingOccurrences.length){
        const next={...editable,view,drawingOccurrences,...(drawingOccurrenceProof?{drawingOccurrenceProof}:{})};
        occurrenceSources.set(next,sources);publish(next);
      }else publish(editable);
    },
  };
}
