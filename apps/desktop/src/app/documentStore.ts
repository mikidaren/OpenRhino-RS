import type { DocSnapshot } from "./types";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { DocumentHistory } from "./documentHistory";
import { clone } from "./sceneHelpers";

type Scene = Readonly<Required<Pick<DocSnapshot,"exactRegistry"|"sceneMeshes"|"sceneCurves"|"cadLineReferences">>>;
type Mode = "record" | "update" | "replace";
type Frame<E> = {scene:Scene; extra:E};
const NO_CAD_REFERENCES=Object.freeze([]) as unknown as RetainedDxfAssets;

// Exact caches are owned together with their immutable registry. Ordinary
// mesh tools still consume mutable arrays: detach those for history only.
function detached(scene:Scene):Scene {
  if (scene.exactRegistry) return scene;
  const {cadLineReferences,...ordinary}=scene;
  return Object.freeze({...clone(ordinary),cadLineReferences});
}

function freezeCache(value:unknown) {
  if (value && typeof value==="object" && !Object.isFrozen(value)) {
    for (const child of Object.values(value)) freezeCache(child);
    Object.freeze(value);
  }
}

function stage(before:Scene, patch:Partial<DocSnapshot>, mode:Mode):Scene | null {
  const {exactRegistry,sceneMeshes,sceneCurves,cadLineReferences}=patch;
  if (before.exactRegistry && exactRegistry===undefined &&
      (sceneMeshes || sceneCurves || patch.deletedMeshIds || patch.subdCages || patch.blockInstances || cadLineReferences)) return null;
  if (mode==="replace" && (exactRegistry===undefined || !sceneMeshes || !sceneCurves))
    throw Error("Incomplete document replacement.");
  if (exactRegistry===undefined && !sceneMeshes && !sceneCurves && !cadLineReferences) return before;
  if (exactRegistry!==undefined && !sceneMeshes) throw Error("Missing exact display meshes.");
  const next = Object.freeze({
    exactRegistry:exactRegistry===undefined ? before.exactRegistry : exactRegistry,
    sceneMeshes:sceneMeshes ?? before.sceneMeshes, sceneCurves:sceneCurves ?? before.sceneCurves,
    cadLineReferences:cadLineReferences ?? (mode==="replace" ? NO_CAD_REFERENCES : before.cadLineReferences),
  });
  if (!Object.isFrozen(next.cadLineReferences)) throw Error("Unverified retained CAD references.");
  if (next.exactRegistry) {
    if (next.cadLineReferences.length) throw Error("Mixed exact and retained CAD document.");
    const ids=new Set<string>();
    if (next.sceneCurves.length || next.sceneMeshes.length!==next.exactRegistry.size)
      throw Error("Mixed or partial exact document.");
    for (const mesh of next.sceneMeshes) {
      const owner=next.exactRegistry.get(mesh.id);
      if (!owner || ids.has(mesh.id) || mesh.bakeSource || owner.triangleFaceIds.length*3!==mesh.indices.length)
        throw Error("Invalid exact display pairing.");
      const previous=before.exactRegistry?.get(mesh.id);
      if (mode!=="replace" && previous &&
          (previous===owner)!==before.sceneMeshes.includes(mesh))
        throw Error("Exact authority and display must change together.");
      ids.add(mesh.id);
    }
    freezeCache(next.sceneMeshes);
    freezeCache(next.sceneCurves);
  } else if (before.exactRegistry && mode!=="replace" && (next.sceneMeshes.length || next.sceneCurves.length)) {
    throw Error("Cannot demote exact objects.");
  }
  return next;
}

/**
 * Only committed geometry lives here. No worker leases, UI candidates or
 * React state in the timeline. E is the host's detached legacy metadata
 * (selection, graph, layers etc.) while those tools migrate.
 */
export class DocumentStore<E> {
  readonly #history=new DocumentHistory<Frame<E>>();
  readonly #listeners=new Set<()=>void>();
  #scene:Scene=Object.freeze({exactRegistry:null,sceneMeshes:[],sceneCurves:[],cadLineReferences:NO_CAD_REFERENCES});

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

  commit(patch:Partial<DocSnapshot>, capture:()=>E, publish:(next:Scene)=>void, mode:Mode="record") {
    const next=stage(this.#scene,patch,mode);
    if (!next) return false;
    this.#history.commit(()=>this.#capture(capture),()=>publish(next),mode);
    this.#install(next);
    return true;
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
    exactRegistry:{get current(){return read().exactRegistry;}},
    cadLineReferencesRef:{get current(){return read().cadLineReferences;}},
  };
}
