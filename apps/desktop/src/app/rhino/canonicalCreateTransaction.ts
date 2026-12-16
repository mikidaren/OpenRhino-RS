import type {TriMeshData} from "../../types/blueprint";
import type {DocumentStore} from "../documentStore";
import {uid} from "../sceneHelpers";
import type {DocSnapshot,LayerState} from "../types";
import type {DocumentOwner} from "./canonicalArchive";
import {ExactDocumentRegistry} from "./exactDocument";

export type CanonicalProfileSelection=Readonly<{
  selectedCurveIds:readonly string[];
  selectedMeshIds:readonly string[];
  lockedCurveIds:readonly string[];
  layers:readonly Pick<LayerState,"name"|"layerHidden"|"layerLocked">[];
  otherSelection:boolean;
}>;

export type CanonicalCreateContext=Readonly<{
  session:object;
  revision:number;
  scene:ReturnType<DocumentStore<unknown>["getSnapshot"]>;
  layer:string;
  writable:boolean;
  /** Current block, group, SubD and dependency arrays, not captured React state. */
  relations:object;
  profileSelection?:CanonicalProfileSelection;
}>;

export type CanonicalCreateHost=Readonly<{
  read():CanonicalCreateContext;
  commit(patch:Partial<DocSnapshot>):boolean;
}>;

export type CanonicalCreatePreview=Readonly<{mesh:TriMeshData;message:string;confirm():boolean;cancel():void}>;
type Addition={mesh:TriMeshData;owner:DocumentOwner};
type Intent={solve():Promise<Addition>;current?(state:CanonicalCreateContext):boolean};

/** One queue for the host's exact creation commands. Only a current receipt
 * can add the checked Rust owner and cache, once, in the existing document. */
export function createCanonicalTransaction(host:CanonicalCreateHost,allowed:(state:CanonicalCreateContext)=>boolean) {
  let generation=0;
  return async function prepare(label:string,makeIntent:(state:CanonicalCreateContext,shellId:string)=>Intent):
      Promise<CanonicalCreatePreview> {
    const ticket=++generation;
    const base=host.read();
    if (!allowed(base)) throw Error(label+" needs a writable layer and compatible loose objects. The document was not changed.");
    const shellId=uid("body");
    if ([...base.scene.sceneMeshes,...base.scene.sceneCurves].some(item=>item.id===shellId))
      throw Error(label+" could not allocate a unique identity. Try again.");
    const intent=makeIntent(base,shellId);
    const current=()=>{
      if (generation!==ticket) return false;
      const state=host.read();
      return state.session===base.session && state.revision===base.revision &&
        state.scene===base.scene && state.layer===base.layer && allowed(state) && (intent.current?.(state) ?? true);
    };
    let addition:Addition;
    try { addition=await intent.solve(); }
    catch (error) {
      if (!current()) throw Error(label+" preview expired.");
      throw error;
    }
    if (!current()) throw Error(label+" preview expired.");
    const {mesh,owner}=addition;
    if (mesh.id!==shellId || owner.shellId!==shellId || mesh.layer!==base.layer ||
        owner.archive.version!=="canonical" || owner.triangleFaceIds.length*3!==mesh.indices.length)
      throw Error("Inconsistent "+label+" receipt.");
    const exactRegistry=base.scene.exactRegistry?.withAdded(owner) ?? ExactDocumentRegistry.fromMixed([owner]);
    const cancel=()=>{if (generation===ticket) generation++;};
    return Object.freeze({
      mesh:structuredClone(mesh),
      message:"Rust B-Rep · "+owner.volume+" m³",
      cancel,
      confirm(){
        const valid=current();
        cancel();
        if (!valid) return false;
        return host.commit({exactRegistry,sceneMeshes:[...base.scene.sceneMeshes,mesh],
          selectedMeshIds:[shellId],selectedCurveIds:[]});
      },
    });
  };
}
