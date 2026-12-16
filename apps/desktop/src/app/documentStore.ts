import type { DocSnapshot } from "./types";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { isCertifiedRetainedDxf } from "../cad/retainedDxfSeal";
import { DocumentHistory } from "./documentHistory";
import { clone } from "./sceneHelpers";
import {
  NO_SKETCH_RECTANGLE_OWNERS, prepareWholeSketchRectangleSolid, stageSketchRectanglePairs, withoutPromotedSketchRectangle,
  type SketchRectangleOwner,
} from "./sketchRectangleOwners";
import type { TriMeshData } from "../types/blueprint";

type Scene = Readonly<Required<Pick<DocSnapshot,"exactRegistry"|"sceneMeshes"|"sceneCurves"|"cadLineReferences"|"sketchRectangleOwners"|"hiddenMeshIds"|"hiddenCurveIds"|"deletedMeshIds">>>;
type Mode = "record" | "update" | "replace";
type Frame<E> = {scene:Scene; extra:E};
export type SketchRectanglePromotionReceipt = Readonly<{source:TriMeshData;mesh:TriMeshData;distance:number}>;
type Promotion = NonNullable<Parameters<typeof stageSketchRectanglePairs>[3]>;
const NO_VISIBILITY_IDS=Object.freeze([]) as unknown as string[];
const NO_CAD_REFERENCES=Object.freeze([]) as unknown as RetainedDxfAssets;

// Exact caches are owned together with their immutable registry. Ordinary
// mesh tools still consume mutable arrays: detach those for history only.
function detached(scene:Scene):Scene {
  if (scene.exactRegistry) return scene;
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

function stage(before:Scene, patch:Partial<DocSnapshot>, mode:Mode,promotion?:Promotion):Scene | null {
  const {exactRegistry,sceneMeshes,sceneCurves,cadLineReferences,sketchRectangleOwners}=patch;
  if (before.exactRegistry && exactRegistry===undefined &&
      (sceneMeshes || sceneCurves || patch.deletedMeshIds || patch.subdCages || patch.blockInstances || cadLineReferences || sketchRectangleOwners)) return null;
  // Only replacement may swap out assets on an already exact document.
  // Building and editing canonical geometry carry the same immutable reference.
  if (mode!=="replace" && before.exactRegistry && cadLineReferences!==undefined &&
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
  if (exactRegistry===undefined && !sceneMeshes && !sceneCurves && !cadLineReferences && !sketchRectangleOwners && !visibilityChanged) return before;
  if (exactRegistry!==undefined && !sceneMeshes) throw Error("Missing exact display meshes.");
  let next:Scene = Object.freeze({
    exactRegistry:exactRegistry===undefined ? before.exactRegistry : exactRegistry,
    sceneMeshes:sceneMeshes ?? before.sceneMeshes, sceneCurves:sceneCurves ?? before.sceneCurves,
    cadLineReferences:cadLineReferences ?? (mode==="replace" ? NO_CAD_REFERENCES : before.cadLineReferences),
    sketchRectangleOwners:rectangleOwners,
    hiddenMeshIds:hiddenMeshIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.hiddenMeshIds),
    hiddenCurveIds:hiddenCurveIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.hiddenCurveIds),
    deletedMeshIds:deletedMeshIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.deletedMeshIds),
  });
  if (rectangleOwners.length && (next.exactRegistry || next.cadLineReferences.length)) return null;
  const paired=stageSketchRectanglePairs(before,next,mode,promotion);
  if (!paired) return null;
  if (paired!==next.sceneMeshes) next=Object.freeze({...next,sceneMeshes:paired});
  if (!Object.isFrozen(next.cadLineReferences)) throw Error("Unverified retained CAD references.");
  if (next.exactRegistry) {
    const referenced=next.cadLineReferences.length>0;
    const ids=new Set<string>();
    if (next.sceneCurves.length || next.sceneMeshes.length!==next.exactRegistry.size)
      throw Error("Mixed or partial exact document.");
    for (const mesh of next.sceneMeshes) {
      const owner=next.exactRegistry.get(mesh.id);
      if (!owner || ids.has(mesh.id) || mesh.bakeSource || owner.triangleFaceIds.length*3!==mesh.indices.length)
        throw Error("Invalid exact display pairing.");
      if (referenced && owner.archive.version!=="canonical")
        throw Error("Retained CAD references require canonical exact bodies.");
      const previous=before.exactRegistry?.get(mesh.id);
      if (mode!=="replace" && previous &&
          (previous===owner)!==before.sceneMeshes.includes(mesh))
        throw Error("Exact authority and display must change together.");
      ids.add(mesh.id);
    }
    // Object.freeze on the array alone is not proof of a verified archive.
    if (referenced && !isCertifiedRetainedDxf(next.cadLineReferences))
      throw Error("Unverified retained CAD references.");
    freezeCache(next.sceneMeshes);
    freezeCache(next.sceneCurves);
  } else if (before.exactRegistry && mode!=="replace" && (next.sceneMeshes.length || next.sceneCurves.length)) {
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

  #commit(patch:Partial<DocSnapshot>, capture:()=>E, publish:(next:Scene)=>void, mode:Mode,promotion?:Promotion) {
    const next=stage(this.#scene,patch,mode,promotion);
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
  // per-frame undo entries. They cannot write to an exact scene.
  updateLegacy({sceneMeshes,sceneCurves}:Partial<Pick<Scene,"sceneMeshes"|"sceneCurves">>, capture:()=>E) {
    if (this.#scene.exactRegistry || (!sceneMeshes && !sceneCurves)) return false;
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
