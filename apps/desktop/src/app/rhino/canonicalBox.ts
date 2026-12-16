import {runCanonical,type CanonicalPlane,type CanonicalReply,type CanonicalRequest} from "../../api/canonicalKernel";
import {isCertifiedRetainedDxf} from "../../cad/retainedDxfSeal";
import type {TriMeshData} from "../../types/blueprint";
import type {DocumentStore} from "../documentStore";
import {uid} from "../sceneHelpers";
import type {DocSnapshot} from "../types";
import {mixedCanonicalIndependent} from "./canonicalArchive";
import {ExactDocumentRegistry} from "./exactDocument";
import {canonicalPart} from "./prismPilot";

type CreateBoxRequest=Extract<CanonicalRequest,{op:"createBox"}>;

/** In metres. Placement origin is the center of the bottom face in its local frame. */
export type CanonicalBoxInput=Readonly<{dims:CreateBoxRequest["dims"];placement:CanonicalPlane}>;
export type CanonicalBoxPreview=Readonly<{mesh:TriMeshData;message:string;confirm():boolean;cancel():void}>;
export type CanonicalBoxContext=Readonly<{
  session:object;
  revision:number;
  scene:ReturnType<DocumentStore<unknown>["getSnapshot"]>;
  layer:string;
  writable:boolean;
  /** Current block, group, SubD and dependency arrays, not captured React state. */
  relations:object;
}>;
export type CanonicalBoxHost=Readonly<{
  read():CanonicalBoxContext;
  commit(patch:Partial<DocSnapshot>):boolean;
}>;

function allowed({scene,layer,writable,relations}:CanonicalBoxContext) {
  const fixedReference=scene.cadLineReferences;
  const referenceCompatible=!fixedReference.length ||
    (scene.exactRegistry?.scope!=="exclusive" && isCertifiedRetainedDxf(fixedReference));
  return Boolean(writable && layer && mixedCanonicalIndependent(relations) &&
    referenceCompatible && !scene.sketchRectangleOwners.length &&
    !scene.exactRegistry?.projectBodies().exactBodies);
}

/** Instantiate once per document host. Hand and AI entry points share this
 * receipt, not mutable previews or independently generated display meshes. */
export function createCanonicalBoxService(host:CanonicalBoxHost,
    solve:(request:CreateBoxRequest)=>Promise<CanonicalReply>=runCanonical) {
  let generation=0;
  return async function prepareExactBox(input:CanonicalBoxInput):Promise<CanonicalBoxPreview> {
    const ticket=++generation;
    const base=host.read();
    if (!allowed(base))
      throw Error("Exact Box needs a writable layer and compatible loose objects. The document was not changed.");
    const {dims,placement}=structuredClone(input);
    if (dims.length!==3 || !dims.every(n=>Number.isFinite(n) && n>0))
      throw Error("Exact Box requires three positive dimensions in metres.");
    const current=()=>{
      if (generation!==ticket) return false;
      const state=host.read();
      return state.session===base.session && state.revision===base.revision &&
        state.scene===base.scene && state.layer===base.layer && allowed(state);
    };
    const shellId=uid("body");
    if ([...base.scene.sceneMeshes,...base.scene.sceneCurves].some(item=>item.id===shellId))
      throw Error("Exact Box could not allocate a unique identity. Try again.");
    const reply=await solve({op:"createBox",protocolVersion:1,unit:"m",shellId,dims,placement});
    if (!current()) throw Error("Exact Box preview expired.");
    if (!reply.ok) throw Error("Rust B-Rep: "+reply.error);
    const {mesh,owner}=canonicalPart(reply,base.layer);
    if (mesh.id!==shellId || owner.shellId!==shellId || owner.triangleFaceIds.length*3!==mesh.indices.length)
      throw Error("Inconsistent Exact Box receipt.");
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
