import type { DocSnapshot } from "./types";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { isCertifiedRetainedDxf } from "../cad/retainedDxfSeal";
import { DocumentHistory } from "./documentHistory";
import type { BlockSnapshot } from "./blockTransaction";
import {
  admitCurveBlockOwnership, detachCurveBlockPeers, preservesCurveBlockOwnership, stageOwnedCurveBlockMove,
  type CurveBlockWrite,type MixedCurveBlocks,type MixedCurveBlockMove,
} from "./mixedCurveBlockOwnership";
import { mixedCanonicalIndependent } from "./rhino/canonicalArchive";
import { clone } from "./sceneHelpers";
import {
  NO_SKETCH_RECTANGLE_OWNERS, prepareWholeSketchRectangleSolid, stageSketchRectanglePairs, withoutPromotedSketchRectangle,
  type SketchRectangleOwner,
} from "./sketchRectangleOwners";
import type { TriMeshData } from "../types/blueprint";

type Scene = Readonly<Required<Pick<DocSnapshot,"exactRegistry"|"sceneMeshes"|"sceneCurves"|"cadLineReferences"|"sketchRectangleOwners"|"hiddenMeshIds"|"hiddenCurveIds"|"deletedMeshIds">> & {mixedCurveBlocks?:MixedCurveBlocks}>;
type Mode = "record" | "update" | "replace";
type Frame<E> = {scene:Scene; extra:E};
export type SketchRectanglePromotionReceipt = Readonly<{source:TriMeshData;mesh:TriMeshData;distance:number}>;
type Promotion = NonNullable<Parameters<typeof stageSketchRectanglePairs>[3]>;
const NO_VISIBILITY_IDS=Object.freeze([]) as unknown as string[];
const NO_CAD_REFERENCES=Object.freeze([]) as unknown as RetainedDxfAssets;

// Exact caches are owned together with their immutable registry. Ordinary
// mesh tools still consume mutable arrays: detach those for history only.
function detached(scene:Scene):Scene {
  if (scene.exactRegistry?.scope==="exclusive") return scene;
  if (scene.exactRegistry?.scope==="mixed") {
    const {exactRegistry,sceneMeshes,sceneCurves,cadLineReferences,sketchRectangleOwners,mixedCurveBlocks,...ordinary}=scene;
    const meshes=sceneMeshes.map(mesh=>exactRegistry.get(mesh.id)?mesh:structuredClone(mesh));
    Object.freeze(meshes);
    const curves=mixedCurveBlocks
      ? detachCurveBlockPeers(sceneCurves,mixedCurveBlocks) : structuredClone(sceneCurves);
    return Object.freeze({...structuredClone(ordinary),sceneMeshes:meshes,sceneCurves:curves,exactRegistry,
      cadLineReferences,sketchRectangleOwners,...(mixedCurveBlocks ? {mixedCurveBlocks} : {})});
  }
  const {cadLineReferences,sketchRectangleOwners,...ordinary}=scene;
  if (!sketchRectangleOwners.length) return Object.freeze({...clone(ordinary),cadLineReferences,sketchRectangleOwners});
  const owned=new Set(sketchRectangleOwners.map(owner=>owner.meshId));
  const sceneMeshes=scene.sceneMeshes.map(mesh=>owned.has(mesh.id)?mesh:clone(mesh));
  Object.freeze(sceneMeshes);
  return Object.freeze({...ordinary,sceneMeshes,sceneCurves:clone(scene.sceneCurves),cadLineReferences,sketchRectangleOwners});
}

function freezeCache(value:unknown) {
  if (value && typeof value==="object" && !Object.isFrozen(value)) {
    for (const child of Object.values(value)) freezeCache(child);
    Object.freeze(value);
  }
}

function stage(before:Scene, patch:Partial<DocSnapshot>, mode:Mode,promotion?:Promotion,curveBlockWrite?:CurveBlockWrite):Scene | null {
  const {exactRegistry,sceneMeshes,sceneCurves,cadLineReferences,sketchRectangleOwners}=patch;
  const priorScope=before.exactRegistry?.scope;
  const scope=exactRegistry===undefined ? priorScope : exactRegistry?.scope;
  const mixed=scope==="mixed";
  if (mode!=="replace" && priorScope && scope && priorScope!==scope) return null;
  if (mixed && !mixedCanonicalIndependent(patch)) return null;
  const priorBlocks=mode==="replace" ? undefined : before.mixedCurveBlocks;
  const mixedCurveBlocks=curveBlockWrite?.blocks ?? priorBlocks;
  if (mixedCurveBlocks && (!mixed || patch.blocks!==undefined || patch.blockInstances!==undefined)) return null;
  if (priorScope==="exclusive" && exactRegistry===undefined &&
      (sceneMeshes || sceneCurves || patch.deletedMeshIds || patch.subdCages || patch.blockInstances || cadLineReferences || sketchRectangleOwners)) return null;
  // An exact operation can only carry the fixed certified reference already
  // in this document, including the first ordinary-to-mixed attachment.
  // Only an explicit replacement may open a different verified project.
  if (mode!=="replace" && (before.exactRegistry || mixed) && cadLineReferences!==undefined &&
      cadLineReferences!==before.cadLineReferences) return null;
  if (mode==="replace" && (exactRegistry===undefined || !sceneMeshes || !sceneCurves))
    throw Error("Incomplete document replacement.");
  const rectangleOwners=sketchRectangleOwners ?? (mode==="replace" ? NO_SKETCH_RECTANGLE_OWNERS : before.sketchRectangleOwners);
  if (rectangleOwners.length) {
    const ids=new Set(rectangleOwners.map(owner=>owner.meshId));
    const hits=(members?:readonly string[])=>members?.some(id=>ids.has(id));
    if (hits(patch.deletedMeshIds) || patch.subdCages?.some(([id])=>ids.has(id)) ||
        patch.groups?.some(group=>hits(group.ids) || hits(group.memberIds)) ||
        patch.blockInstances?.some(block=>ids.has(block.id) || hits(block.objectIds) || hits(block.memberIds)) ||
        patch.historyLinks?.some(link=>hits(link))) return null;
  }
  const {hiddenMeshIds,hiddenCurveIds,deletedMeshIds}=patch;
  const visibilityChanged=hiddenMeshIds!==undefined || hiddenCurveIds!==undefined || deletedMeshIds!==undefined;
  if (exactRegistry===undefined && !sceneMeshes && !sceneCurves && !cadLineReferences && !sketchRectangleOwners && !visibilityChanged && !curveBlockWrite) return before;
  if (exactRegistry!==undefined && !sceneMeshes) throw Error("Missing exact display meshes.");
  let next:Scene = Object.freeze({
    exactRegistry:exactRegistry===undefined ? before.exactRegistry : exactRegistry,
    sceneMeshes:sceneMeshes ?? before.sceneMeshes,
    sceneCurves:curveBlockWrite?.curves ?? sceneCurves ?? before.sceneCurves,
    ...(mixedCurveBlocks ? {mixedCurveBlocks} : {}),
    cadLineReferences:cadLineReferences ?? (mode==="replace" ? NO_CAD_REFERENCES : before.cadLineReferences),
    sketchRectangleOwners:rectangleOwners,
    hiddenMeshIds:hiddenMeshIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.hiddenMeshIds),
    hiddenCurveIds:hiddenCurveIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.hiddenCurveIds),
    deletedMeshIds:deletedMeshIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.deletedMeshIds),
  });
  if (priorBlocks && !curveBlockWrite &&
      (before.sceneMeshes!==next.sceneMeshes || before.sceneCurves!==next.sceneCurves) &&
      !preservesCurveBlockOwnership(priorBlocks,before,next)) return null;
  if (rectangleOwners.length && (next.exactRegistry || next.cadLineReferences.length)) return null;
  const paired=stageSketchRectanglePairs(before,next,mode,promotion);
  if (!paired) return null;
  if (paired!==next.sceneMeshes) next=Object.freeze({...next,sceneMeshes:paired});
  if (!Object.isFrozen(next.cadLineReferences)) throw Error("Unverified retained CAD references.");
  const priorOwners=mode==="replace" ? null : before.exactRegistry;
  const registry=next.exactRegistry;
  if (priorOwners?.scope==="mixed" && [...next.sceneMeshes,...next.sceneCurves].some(obj=>
      obj.id && priorOwners.get(obj.id) && !registry?.get(obj.id))) return null;
  if (registry) {
    const referenced=next.cadLineReferences.length>0;
    if (!mixed && (next.sceneCurves.length || next.sceneMeshes.length!==registry.size))
      throw Error("Mixed or partial exact document.");
    const invalid=(message:string) => {
      if (mixed && mode!=="replace") return null;
      throw Error(message);
    };
    const ids=new Set<string>(), caches:TriMeshData[]=[];
    const oldIds=mixed && mode!=="replace"
      ? new Set([...before.sceneMeshes,...before.sceneCurves].map(obj=>obj.id)) : undefined;
    for (const mesh of next.sceneMeshes) {
      if (!mesh.id || ids.has(mesh.id)) return invalid("Invalid exact display pairing.");
      ids.add(mesh.id);
      const owner=registry.get(mesh.id);
      if (!owner && mixed) continue;
      if (!owner || mesh.bakeSource || owner.triangleFaceIds.length*3!==mesh.indices.length)
        return invalid("Invalid exact display pairing.");
      if (mixedCurveBlocks && owner.archive.version!=="canonical")
        return invalid("Mixed curve blocks require canonical exact bodies.");
      if (referenced && owner.archive.version!=="canonical")
        throw Error("Retained CAD references require canonical exact bodies.");
      const previous=priorOwners?.get(mesh.id);
      if ((!previous && oldIds?.has(mesh.id)) ||
          (previous && (previous===owner)!==before.sceneMeshes.includes(mesh)))
        return invalid("Exact authority and display must change together.");
      caches.push(mesh);
    }
    if (caches.length!==registry.size) return invalid("Missing exact display cache.");
    for (const curve of next.sceneCurves) {
      if (!curve.id) continue;
      if (ids.has(curve.id)) return invalid("Mixed geometry IDs must be unique.");
      ids.add(curve.id);
    }
    if (mixed && next.deletedMeshIds.some(id=>registry.get(id)))
      return invalid("An exact owner cannot have a legacy mesh tombstone.");
    // Object.freeze on the array alone is not proof of a verified archive.
    if (referenced && !isCertifiedRetainedDxf(next.cadLineReferences))
      throw Error("Unverified retained CAD references.");
    if (mixed) {
      caches.forEach(freezeCache);
      // Retain the staged array identity for the resize receipt's compare-and-swap.
      Object.freeze(next.sceneMeshes);
      if (mixedCurveBlocks) Object.freeze(next.sceneCurves);
    }
    else {
      freezeCache(next.sceneMeshes);
      freezeCache(next.sceneCurves);
    }
  } else if (priorOwners?.scope==="exclusive" && (next.sceneMeshes.length || next.sceneCurves.length)) {
    throw Error("Cannot demote exact objects.");
  }
  return next;
}

/**
 * Geometry and its effective visibility are one committed snapshot. React's
 * external-store render must never pair new geometry with old ID masks.
 * No worker leases, UI candidates or
 * React state in the timeline. E is the host's detached legacy metadata
 * (selection, graph, layers etc.) while those tools migrate.
 */
export class DocumentStore<E> {
  readonly #history=new DocumentHistory<Frame<E>>();
  readonly #listeners=new Set<()=>void>();
  #rectanglePromotion?:{
    receipt:SketchRectanglePromotionReceipt;scene:Scene;owner:SketchRectangleOwner;
    session:object;revision:number;marker:number;
  };
  #scene:Scene=Object.freeze({exactRegistry:null,sceneMeshes:[],sceneCurves:[],cadLineReferences:NO_CAD_REFERENCES,
    sketchRectangleOwners:NO_SKETCH_RECTANGLE_OWNERS,
    hiddenMeshIds:NO_VISIBILITY_IDS,hiddenCurveIds:NO_VISIBILITY_IDS,deletedMeshIds:NO_VISIBILITY_IDS});

  get session() { return this.#history.session; }
  get revision() { return this.#history.revision; }
  get marker() { return this.#history.marker; }
  get hasHistory() { return this.#history.hasHistory; }
  clear() { this.#history.clear(); }
  getSnapshot=()=>this.#scene;
  subscribe=(listener:()=>void)=>{
    this.#listeners.add(listener);
    return ()=>{this.#listeners.delete(listener);};
  };

  // Stable, read-only adapters for existing command callbacks.
  readonly refs = views(this.getSnapshot);

  #capture(capture:()=>E):Frame<E> {
    return {scene:detached(this.#scene),extra:capture()};
  }
  checkpoint(capture:()=>E) {
    this.#history.checkpoint(this.#capture(capture));
  }

  #install(next:Scene) {
    if (this.#scene===next) return;
    this.#scene=next;
    for (const listener of this.#listeners) listener();
  }

  #commit(patch:Partial<DocSnapshot>, capture:()=>E, publish:(next:Scene)=>void, mode:Mode,promotion?:Promotion,curveBlockWrite?:CurveBlockWrite) {
    const next=stage(this.#scene,patch,mode,promotion,curveBlockWrite);
    if (!next) return false;
    this.#rectanglePromotion=undefined;
    this.#history.commit(()=>this.#capture(capture),()=>publish(next),mode);
    this.#install(next);
    return true;
  }

  /** Check staged owner-bearing file data before clearing any live host UI. */
  canReplaceWithSketchRectangles(patch:Partial<DocSnapshot>) {
    return Boolean(patch.sketchRectangleOwners?.length && stage(this.#scene,patch,"replace"));
  }

  commit(patch:Partial<DocSnapshot>,capture:()=>E,publish:(next:Scene)=>void,mode:Mode="record") {
    return this.#commit(patch,capture,publish,mode);
  }

  /** Pilot only, not called by App or the project codec. The trusted host
   * supplies its current relation snapshot; only the first canonical attach
   * can enroll these complete curve blocks without changing ordinary geometry. */
  admitMixedCurveBlocks(
    {exactRegistry,sceneMeshes}:Pick<DocSnapshot,"exactRegistry"|"sceneMeshes">,
    relations:BlockSnapshot,capture:()=>E,publish:(next:Scene)=>void,
  ) {
    const base=this.#scene;
    if (base.exactRegistry || base.cadLineReferences.length ||
        exactRegistry?.scope!=="mixed" || sceneMeshes.length!==base.sceneMeshes.length+exactRegistry.size ||
        base.sceneMeshes.some((mesh,i)=>mesh!==sceneMeshes[i]) ||
        sceneMeshes.slice(base.sceneMeshes.length).some(mesh=>exactRegistry.get(mesh.id)?.archive.version!=="canonical"))
      return false;
    const {blocks,blockInstances,...others}=relations;
    if (!mixedCanonicalIndependent(others)) return false;
    const enrolled=admitCurveBlockOwnership({blocks,blockInstances},{sceneMeshes,sceneCurves:base.sceneCurves});
    return Boolean(enrolled && this.#commit({exactRegistry,sceneMeshes},capture,publish,"record",undefined,enrolled));
  }

  /** One explicit placement, no implicit target expansion. Only this
   * transaction can write owned geometry and its insertion together. */
  moveMixedCurveBlock(
    input:MixedCurveBlockMove,unavailable:ReadonlySet<string>,capture:()=>E,publish:(next:Scene)=>void,
  ) {
    const base=this.#scene, relations=base.mixedCurveBlocks;
    if (!relations) return false;
    const moved=stageOwnedCurveBlockMove(relations,base,input,new Set([...unavailable,...base.hiddenCurveIds]));
    return Boolean(moved && this.#commit({},capture,publish,"record",undefined,moved));
  }

  /** Host still owns tool/profile/layer/pointer checks. The receipt binds only
   * the exact certified geometry, owner and document state, never a UI choice. */
  prepareSketchRectanglePromotion(source:TriMeshData,distance:number): SketchRectanglePromotionReceipt|undefined {
    this.#rectanglePromotion=undefined; // A missing/new sample also revokes the previous preview.
    const scene=this.#scene;
    const owner=scene.sketchRectangleOwners.find(o=>o.meshId===source.id);
    if (!owner || scene.exactRegistry || scene.cadLineReferences.length || !scene.sceneMeshes.includes(source)) return;
    const mesh=prepareWholeSketchRectangleSolid(owner,source,distance);
    if (!mesh) return;
    const receipt=Object.freeze({source,mesh,distance});
    this.#rectanglePromotion={receipt,scene,owner,session:this.session,revision:this.revision,marker:this.marker};
    return receipt;
  }

  cancelSketchRectanglePromotion(receipt:SketchRectanglePromotionReceipt) {
    if (this.#rectanglePromotion?.receipt===receipt) this.#rectanglePromotion=undefined;
  }

  commitSketchRectanglePromotion(
    receipt:SketchRectanglePromotionReceipt,capture:()=>E,publish:(patch:Partial<DocSnapshot>,next:Scene)=>void,
  ) {
    const expected=this.#rectanglePromotion;
    if (expected?.receipt!==receipt) return false;
    this.#rectanglePromotion=undefined;
    if (expected.scene!==this.#scene || expected.session!==this.session ||
        expected.revision!==this.revision || expected.marker!==this.marker) return false;
    const solid=clone(receipt.mesh); // A verified closed result returns to the ordinary mutable scene family.
    const patch={sceneMeshes:this.#scene.sceneMeshes.map(mesh=>mesh===receipt.source?solid:mesh),
      sketchRectangleOwners:withoutPromotedSketchRectangle(this.#scene.sketchRectangleOwners,expected.owner),
      selectedMeshIds:[solid.id],selectedCurveIds:[]};
    return this.#commit(patch,capture,next=>publish(patch,next),"record",{owner:expected.owner,source:receipt.source,solid});
  }

  // Slider / grip updates participate in revision checks without adding
  // per-frame undo entries. The mixed owner checks protect canonical caches.
  updateLegacy({sceneMeshes,sceneCurves}:Partial<Pick<Scene,"sceneMeshes"|"sceneCurves">>, capture:()=>E) {
    if (this.#scene.exactRegistry?.scope==="exclusive" || (!sceneMeshes && !sceneCurves)) return false;
    return this.commit({sceneMeshes,sceneCurves},capture,()=>{},"update");
  }

  #travel(direction:"undo"|"redo", capture:()=>E, restore:(extra:E)=>void) {
    let next=this.#scene;
    const changed=this.#history[direction](()=>this.#capture(capture),frame=>{
      next=detached(frame.scene);
      restore(frame.extra);
    });
    if (changed) this.#install(next);
    return changed;
  }
  undo(capture:()=>E,restore:(extra:E)=>void) { return this.#travel("undo",capture,restore); }
  redo(capture:()=>E,restore:(extra:E)=>void) { return this.#travel("redo",capture,restore); }
}

function views(read:()=>Scene) {
  return {
    sceneMeshesRef:{get current(){return read().sceneMeshes;}},
    sceneCurvesRef:{get current(){return read().sceneCurves;}},
    hiddenMeshIdsRef:{get current(){return read().hiddenMeshIds;}},
    hiddenCurveIdsRef:{get current(){return read().hiddenCurveIds;}},
    deletedMeshIdsRef:{get current(){return read().deletedMeshIds;}},
    exactRegistry:{get current(){return read().exactRegistry;}},
    cadLineReferencesRef:{get current(){return read().cadLineReferences;}},
  };
}
