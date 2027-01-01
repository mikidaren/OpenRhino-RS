import type { DocSnapshot } from "./types";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { isCertifiedRetainedDxf } from "../cad/retainedDxfSeal";
import { DocumentHistory } from "./documentHistory";
import { NativeAnnotationHistory,type NativeAnnotationAnchor } from "./nativeAnnotationHistory";
import { EMPTY_GRAPH } from "./constants";
import { mixedCanonicalIndependent } from "./rhino/canonicalArchive";
import { clone } from "./sceneHelpers";
import {
  NO_SKETCH_RECTANGLE_OWNERS, prepareWholeSketchRectangleSolid, stageSketchRectanglePairs, withoutPromotedSketchRectangle,
  type SketchRectangleOwner,type SketchRectangleOwners,type SketchRectangleStyle,
  buildSketchRectangleMesh,decodeSketchRectangleOwners,matchesSketchRectangleDisplay,sketchRectangleOwnerFormat,
} from "./sketchRectangleOwners";
import type { RhinoUnitSystem,TriMeshData,Vec3 } from "../types/blueprint";
import {projectKernelReadReply,kernelDisplayPick,type KernelReadReply,type KernelReadProjection,type KernelRenderCache} from "./kernelReadProjection";
import { DEFAULT_MODEL_UNITS,isModelUnit } from "./modelUnits";

type Scene = Readonly<Required<Pick<DocSnapshot,"exactRegistry"|"sceneMeshes"|"sceneCurves"|"cadLineReferences"|"sketchRectangleOwners"|"hiddenMeshIds"|"hiddenCurveIds"|"deletedMeshIds"|"modelUnits">>>;
import type {KernelReadProjectionV2,KernelReadLeaseV2} from "./kernelReadProjectionV2";
type Binding = {session:object;active:boolean;holdsAuthoring:boolean;adoption?:object} &
  ({protocol:1;view?:KernelReadProjection}|{protocol:2;view?:KernelReadProjectionV2});
function validReadV2(view:KernelReadProjectionV2,lease:KernelReadLeaseV2,id:string) {
  return view.documentId===id&&lease.documentId===id&&lease.revision===view.revision&&
    Number.isSafeInteger(view.revision)&&view.revision>=0&&
    (view.revision>0||(!view.caches.length&&!view.unavailable.length&&!view.undoDepth&&!view.redoDepth));
}

type Mode = "record" | "update" | "replace";
export type DocumentUndoScope = "full" | "bake-scene" | "blueprint" | "annotations";
type Frame<E> = {scene:Scene; extra:E; scope:DocumentUndoScope};
const BAKE_SCENE_KEYS = ["sceneMeshes","sceneCurves","selectedMeshIds","selectedCurveIds"] as const;
const SELECTION_FIELDS=new Set<keyof DocSnapshot>(["selectedMeshIds","selectedCurveIds"]);
// These host fields are written by the standalone checkpoint codec. They
// may change without starting a competing legacy geometry Undo journal.
const KERNEL_HOST_FIELDS=new Set<keyof DocSnapshot>([...SELECTION_FIELDS,"modelUnits","cplane",
  "layoutSheet","commentGroups","annotations","sceneLights","referenceImages","graph","layers","activeLayer"]);
export type SketchRectanglePromotionReceipt = Readonly<{source:TriMeshData;mesh:TriMeshData;distance:number}>;
type AuthoredDivision = NonNullable<Parameters<typeof stageSketchRectanglePairs>[4]>;
export type AuthoredRectangleTicket = Readonly<{source:TriMeshData;owner:SketchRectangleOwner;session:object}>;
type Promotion = NonNullable<Parameters<typeof stageSketchRectanglePairs>[3]>;
const NO_VISIBILITY_IDS=Object.freeze([]) as unknown as string[];
const NO_CAD_REFERENCES=Object.freeze([]) as unknown as RetainedDxfAssets;

// Exact caches are owned together with their immutable registry. Ordinary
// mesh tools still consume mutable arrays: detach those for history only.
function detached(scene:Scene):Scene {
  if (scene.exactRegistry?.scope==="exclusive") return scene;
  if (scene.exactRegistry?.scope==="mixed") {
    const {exactRegistry,sceneMeshes,cadLineReferences,sketchRectangleOwners,...ordinary}=scene;
    const meshes=sceneMeshes.map(mesh=>exactRegistry.get(mesh.id)?mesh:structuredClone(mesh));
    Object.freeze(meshes);
    return Object.freeze({...structuredClone(ordinary),sceneMeshes:meshes,exactRegistry,
      cadLineReferences,sketchRectangleOwners});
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

function stage(before:Scene, patch:Partial<DocSnapshot>, mode:Mode,promotion?:Promotion,authored?:AuthoredDivision):Scene | null {
  const {exactRegistry,sceneMeshes,sceneCurves,cadLineReferences,sketchRectangleOwners}=patch;
  const priorScope=before.exactRegistry?.scope;
  const scope=exactRegistry===undefined ? priorScope : exactRegistry?.scope;
  const mixed=scope==="mixed";
  if (mode!=="replace" && priorScope && scope && priorScope!==scope) return null;
  if (mixed && !mixedCanonicalIndependent(patch)) return null;
  if (patch.modelUnits!==undefined && !isModelUnit(patch.modelUnits)) return null;
  const modelUnits=patch.modelUnits ?? (mode==="replace" ? DEFAULT_MODEL_UNITS : before.modelUnits);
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
  if (exactRegistry===undefined && !sceneMeshes && !sceneCurves && !cadLineReferences &&
      !sketchRectangleOwners && !visibilityChanged && modelUnits===before.modelUnits) return before;
  if (exactRegistry!==undefined && !sceneMeshes) throw Error("Missing exact display meshes.");
  let next:Scene = Object.freeze({
    exactRegistry:exactRegistry===undefined ? before.exactRegistry : exactRegistry,
    modelUnits,
    sceneMeshes:sceneMeshes ?? before.sceneMeshes, sceneCurves:sceneCurves ?? before.sceneCurves,
    cadLineReferences:cadLineReferences ?? (mode==="replace" ? NO_CAD_REFERENCES : before.cadLineReferences),
    sketchRectangleOwners:rectangleOwners,
    hiddenMeshIds:hiddenMeshIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.hiddenMeshIds),
    hiddenCurveIds:hiddenCurveIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.hiddenCurveIds),
    deletedMeshIds:deletedMeshIds ?? (mode==="replace" ? NO_VISIBILITY_IDS : before.deletedMeshIds),
  });
  if (rectangleOwners.length && (next.exactRegistry || next.cadLineReferences.length)) return null;
  const paired=stageSketchRectanglePairs(before,next,mode,promotion,authored);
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
  #mutating=false;
  #kernel?:Binding;
  #authoredRectangles=new WeakMap<TriMeshData,AuthoredRectangleTicket>();
  #rectanglePromotion?:{
    receipt:SketchRectanglePromotionReceipt;scene:Scene;owner:SketchRectangleOwner;
    session:object;revision:number;marker:number;
  };
  #scene:Scene=Object.freeze({exactRegistry:null,modelUnits:DEFAULT_MODEL_UNITS,sceneMeshes:[],sceneCurves:[],cadLineReferences:NO_CAD_REFERENCES,
    sketchRectangleOwners:NO_SKETCH_RECTANGLE_OWNERS,
    hiddenMeshIds:NO_VISIBILITY_IDS,hiddenCurveIds:NO_VISIBILITY_IDS,deletedMeshIds:NO_VISIBILITY_IDS});

  constructor(initialUnits?:RhinoUnitSystem) {
    if (isModelUnit(initialUnits) && initialUnits!==DEFAULT_MODEL_UNITS)
      this.#scene=Object.freeze({...this.#scene,modelUnits:initialUnits});
  }

  get session() { return this.#history.session; }
  get revision() { return this.#history.revision; }
  get marker() { return this.#history.marker; }
  get hasHistory() { return this.#history.hasHistory; }
  get hasNonBlueprintHistory() { return this.#history.some(frame=>frame.scope!=="blueprint"); }
  /** A pre-native graph edit can be revisited after native geometry has been undone. */
  #annotationHistory=new NativeAnnotationHistory<E>();
  #annotationAnchor(binding=this.#kernel,view=binding?.protocol===2?binding.view:undefined):NativeAnnotationAnchor|undefined{
    return binding?.protocol===2&&binding.active&&binding.session===this.session&&view?{owner:binding,documentId:view.documentId,revision:view.revision,undoDepth:view.undoDepth,redoDepth:view.redoDepth}:undefined;
  }
  canTravelNativeAnnotations(direction:"undo"|"redo"){
    const anchor=this.#annotationAnchor();return !!anchor&&!this.#kernel?.holdsAuthoring&&this.#annotationHistory.canTravel(anchor,direction);
  }
  canRedoNativeHistoryV2(){const anchor=this.#annotationAnchor();return !anchor||this.#annotationHistory.nativeRedoAllowed(anchor);}
  expectNativeHistoryTravelV2(direction:"undo"|"redo",lease:KernelReadLeaseV2){
    const anchor=this.#annotationAnchor();return anchor&&anchor.documentId===lease.documentId&&anchor.revision===lease.revision?this.#annotationHistory.expect(anchor,direction):undefined;
  }
  canTravelBlueprint(direction:"undo"|"redo") {
    const b=this.#kernel;
    return b?.protocol===2&&b.active&&b.session===this.session&&!b.holdsAuthoring&&
      b.view?.undoDepth===0&&this.#history.peek(direction)?.scope==="blueprint";
  }
  clear() { this.#withMutation(undefined,()=>{if(!this.hasKernelHistoryAuthority())this.#history.clear();}); }
  getSnapshot=()=>this.#scene;
  subscribe=(listener:()=>void)=>{
    this.#listeners.add(listener);
    return ()=>{this.#listeners.delete(listener);};
  };

  /** Separate external-store output from the live Rust session. Legacy
   * snapshots, archive projection and Undo never own these display buffers. */
  hasKernelReadBinding=()=>this.#kernel?.session===this.session;
  getKernelReadProjection=()=>this.hasKernelReadBinding()&&this.#kernel?.protocol===1?this.#kernel.view:undefined;
  hasKernelReadBindingV2=()=>this.hasKernelReadBinding()&&this.#kernel?.protocol===2;
  getKernelReadProjectionV2=()=>this.hasKernelReadBindingV2()&&this.#kernel?.protocol===2?this.#kernel.view:undefined;
  hasKernelHistoryAuthority=()=>this.#kernel?.session===this.session&&
    (this.#kernel.holdsAuthoring||(this.#kernel.view?.revision??0)>0);
  pickKernelDisplay(cache:KernelRenderCache,kind:"face"|"edge",index:number) {
    return this.#kernel?.active?kernelDisplayPick(this.getKernelReadProjection(),cache,kind,index):undefined;
  }

  /** Trusted transport handoff. A previously opened binding cannot retarget
   * a later Store session and only matching, strictly newer acknowledgements
   * can replace published caches. Never call this with project file data. */
  bindKernelReadProjection(documentId:string,adoption?:object) {
    const owner=this.#kernel;
    const previous=owner?.protocol===1?owner:undefined;
    if(this.#mutating||owner?.protocol===2&&owner.session===this.session)return;
    const adopting=!!adoption&&previous?.session===this.session&&previous.adoption===adoption&&previous.view?.documentId===documentId;
    if(!documentId||this.#scene.exactRegistry||adoption&&!adopting||
        !adopting&&previous?.session===this.session&&(previous.active||this.hasKernelHistoryAuthority()||previous.view?.caches.length))return;
    const binding:Extract<Binding,{protocol:1}>=adopting?previous!:{protocol:1,session:this.session,active:true,holdsAuthoring:false};
    binding.active=true;
    if(adopting)delete previous!.adoption;
    this.#kernel=binding;
    const current=()=>binding.active&&this.#kernel===binding&&this.session===binding.session;
    return Object.freeze({
      current,
      holdAuthoring:()=>{
        if(this.#mutating||!current()||binding.holdsAuthoring||this.hasHistory||this.#scene.exactRegistry||
            this.#scene.sceneMeshes.length||this.#scene.sceneCurves.length||
            this.#scene.cadLineReferences.length||this.#scene.sketchRectangleOwners.length)return false;
        binding.holdsAuthoring=true;
        return true;
      },
      releaseAuthoring:()=>{if(current()&&!this.#mutating)binding.holdsAuthoring=false;},
      // Retire the transport receipt immediately without exposing its last
      // owned IDs to legacy authoring. New/Open rotates the Store session.
      dispose:()=>{binding.active=false;},
      accept:(reply:KernelReadReply,expectedRevision:number|undefined)=>this.#withMutation(false,()=>{
        if(!current()||binding.view?.revision!==expectedRevision||
            (expectedRevision!==undefined&&reply.revision<=expectedRevision))return false;
        let view:KernelReadProjection|undefined;
        try {view=projectKernelReadReply(reply,documentId);} catch {return false;}
        if(!view)return false;
        // Exact display may not borrow an already existing legacy entity ID.
        const legacy=new Set([...this.#scene.sceneMeshes,...this.#scene.sceneCurves].map(item=>item.id));
        if(view.caches.some(cache=>legacy.has(cache.shellId)))return false;
        binding.view=view;
        for(const listener of this.#listeners)listener();
        return true;
      }),
    });
  }

  #isEmptyHost() {
    const s=this.#scene;
    return !s.exactRegistry&&!s.sceneMeshes.length&&!s.sceneCurves.length&&!s.cadLineReferences.length&&
      !s.sketchRectangleOwners.length&&!s.hiddenMeshIds.length&&!s.hiddenCurveIds.length&&!s.deletedMeshIds.length;
  }

  /** Full committed Rust reads are display-only and never join legacy history. */
  bindKernelReadProjectionV2(documentId:string,adoption?:object) {
    const owner=this.#kernel;
    const previous=owner?.protocol===2&&owner.session===this.session?owner:undefined;
    const adopting=!!adoption&&previous?.adoption===adoption&&previous.view?.documentId===documentId;
    if(this.#mutating||!documentId||!this.#isEmptyHost()||this.hasNonBlueprintHistory||adoption&&!adopting||
        !adopting&&owner?.session===this.session&&(owner.active||this.hasKernelHistoryAuthority()||owner.adoption))return;
    const binding:Extract<Binding,{protocol:2}>=adopting?previous!:{protocol:2,session:this.session,active:false,holdsAuthoring:false};
    binding.active=true;
    delete binding.adoption;
    this.#kernel=binding;
    const current=()=>binding.active&&this.#kernel===binding&&this.session===binding.session;
    return Object.freeze({
      current,
      holdAuthoring:()=>{
        if(this.#mutating||!current()||binding.holdsAuthoring||this.hasNonBlueprintHistory||!this.#isEmptyHost())return false;
        binding.holdsAuthoring=true;
        return true;
      },
      releaseAuthoring:()=>{if(current()&&!this.#mutating)binding.holdsAuthoring=false;},
      dispose:()=>{binding.active=false;},
      accept:(view:KernelReadProjectionV2,lease:KernelReadLeaseV2)=>this.#withMutation(false,()=>{
        if(!current()||!validReadV2(view,lease,documentId)||!this.#isEmptyHost()||this.hasNonBlueprintHistory||
            (binding.view!==undefined&&view.revision<binding.view.revision))return false;
        // Refresh/no-op at the current revision is allowed only for identical
        // committed content. Leave reference identity and subscribers alone.
        if(binding.view?.revision===view.revision)
          return binding.view===view||JSON.stringify(binding.view)===JSON.stringify(view);
        if(view.revision>0&&!binding.holdsAuthoring)return false;
        const before=this.#annotationAnchor(binding,binding.view),next=this.#annotationAnchor(binding,view);
        if(before&&next)this.#annotationHistory.observe(before,next);
        binding.view=view;
        for(const listener of this.#listeners)listener();
        return true;
      }),
    });
  }

  #writesKernelDisplay(patch:Partial<DocSnapshot>,mode:Mode) {
    if(this.#kernel?.session!==this.session)return false;
    const view=this.#kernel.view;
    // An actual validated Open can replace an empty bootstrap. Never mix
    // authored registries or re-enter old exact authoring in a bound session.
    if(patch.exactRegistry)return mode!=="replace"||!!view?.caches.length;
    if(!view?.caches.length)return false;
    const owned=this.#kernel.protocol===1?new Set(this.#kernel.view?.caches.map(c=>c.shellId)):
      new Set(this.#kernel.view?.caches.map(c=>c.bodyId));
    const touches=(ids?:readonly string[])=>ids?.some(id=>owned.has(id));
    return [...(patch.sceneMeshes??[]),...(patch.sceneCurves??[])].some(entity=>entity.id&&owned.has(entity.id))||
      touches(patch.deletedMeshIds)||patch.subdCages?.some(([id])=>owned.has(id))||
      patch.groups?.some(group=>touches(group.ids)||touches(group.memberIds))||
      patch.blockInstances?.some(block=>owned.has(block.id)||touches(block.objectIds)||touches(block.memberIds))||
      patch.historyLinks?.some(touches);
  }

  // Stable, read-only adapters for existing command callbacks.
  readonly refs = views(this.getSnapshot);

  #capture(capture:()=>E,scope:DocumentUndoScope="full"):Frame<E> {
    return {scene:detached(this.#scene),extra:capture(),scope};
  }
  checkpoint(capture:()=>E) {
    this.#withMutation(undefined,()=>{if(!this.hasKernelHistoryAuthority())this.#history.checkpoint(this.#capture(capture));});
  }

  // Capture, projection and subscriber callbacks are synchronous. A
  // nested write would stage against the live old scene and let the outer
  // mutation later publish its now-stale candidate over the nested result.
  #withMutation<T>(refused:T, run:()=>T):T {
    if (this.#mutating) return refused;
    this.#mutating=true;
    try { return run(); }
    finally { this.#mutating=false; }
  }

  #install(next:Scene) {
    if (this.#scene===next) return;
    this.#scene=next;
    for (const listener of this.#listeners) listener();
  }

  #commit(patch:Partial<DocSnapshot>, capture:()=>E, publish:(next:Scene)=>void, mode:Mode,promotion?:Promotion,authored?:AuthoredDivision,scope:DocumentUndoScope="full") {
    return this.#withMutation(false,()=>this.#commitInsideMutation(patch,capture,publish,mode,promotion,authored,scope));
  }

  #commitInsideMutation(patch:Partial<DocSnapshot>, capture:()=>E, publish:(next:Scene)=>void, mode:Mode,promotion?:Promotion,authored?:AuthoredDivision,scope:DocumentUndoScope="full") {
    const authority=this.hasKernelHistoryAuthority();
    const fields=Object.keys(patch) as (keyof DocSnapshot)[];
    const selectionOnly=fields.length>0&&fields.every(key=>SELECTION_FIELDS.has(key));
    if(authority&&(mode==="replace"||!fields.length||fields.some(key=>!KERNEL_HOST_FIELDS.has(key))||
        this.#kernel?.holdsAuthoring&&!selectionOnly))return false;
    if(this.#writesKernelDisplay(patch,mode))return false;
    const next=stage(this.#scene,patch,mode,promotion,authored);
    if (!next) return false;
    this.#rectanglePromotion=undefined;
    const annotationAnchor=mode==="record"&&fields.length>0&&fields.every(key=>key==="annotations"||key==="layoutSheet"||key==="sceneLights")?this.#annotationAnchor():undefined;
    if(annotationAnchor){
      const before=capture();
      this.#history.commit(()=>this.#capture(capture,scope),()=>publish(next),"update");
      this.#annotationHistory.record(annotationAnchor,before);
    }else if(authority&&selectionOnly) publish(next);
    else this.#history.commit(()=>this.#capture(capture,scope),()=>publish(next),authority?"update":mode);
    this.#install(next);
    return true;
  }

  /** Confirmed New only. Do not weaken ordinary replace/Open: pending or
   * superseded exact documents must never be discarded by this seam. */
  replaceWithBlankAfterExactV2(patch:Partial<DocSnapshot>,capture:()=>E,publish:(next:Scene)=>void,
      expected:KernelReadProjectionV2,current:()=>boolean) {
    return this.#withMutation(false,()=>{
      const b=this.#kernel;
      if(!b||b.protocol!==2||!b.active||b.session!==this.session||b.adoption||b.holdsAuthoring||
          !expected||b.view!==expected||this.hasNonBlueprintHistory||!this.#isEmptyHost()||!current())return false;
      if(patch.exactRegistry!==null||!Array.isArray(patch.sceneMeshes)||!Array.isArray(patch.sceneCurves)||
          Object.entries(patch).some(([k,v])=>k!=="layers"&&Array.isArray(v)&&v.length!==0)||
          patch.graph&&patch.graph!==EMPTY_GRAPH||patch.layerIsolation||
          patch.archPropsMap&&Object.keys(patch.archPropsMap).length)return false;
      const next=stage(this.#scene,patch,"replace");
      if(!next||!current())return false;
      this.#history.commit(()=>this.#capture(capture),()=>publish(next),"replace");
      b.active=false;
      this.#kernel=undefined;
      this.#rectanglePromotion=undefined;
      this.#install(next);
      return true;
    });
  }

  /** Cold only: install detached Rust projection with the new scene, before
   * notifying. The existing empty carrier is retired by its owning effect. */
  replaceWithColdKernel(patch:Partial<DocSnapshot>,capture:()=>E,publish:(next:Scene)=>void,
      reply:KernelReadReply,adoption:object,current:()=>boolean) {
    return this.#withMutation(false,()=>{
      const prior=this.getKernelReadProjection()??this.getKernelReadProjectionV2();
      if(!current()||this.hasKernelHistoryAuthority()||this.hasHistory||this.#scene.exactRegistry||this.#scene.sceneMeshes.length||
          this.#scene.sceneCurves.length||this.#scene.cadLineReferences.length||
          (prior?.revision??0)>0||prior?.documentId===reply.documentId)return false;
      const next=stage(this.#scene,patch,"replace");
      if(!next||next.exactRegistry||next.sceneMeshes.length||next.sceneCurves.length||next.cadLineReferences.length||
          next.sketchRectangleOwners.length)return false;
      const view=projectKernelReadReply(reply,reply.documentId);
      if(!view)return false;
      this.#rectanglePromotion=undefined;
      this.#history.commit(()=>this.#capture(capture),()=>publish(next),"replace");
      this.#kernel={protocol:1,session:this.session,active:false,holdsAuthoring:false,view,adoption};
      this.#install(next);
      return true;
    });
  }

  /** Atomically install a detached, correlated stage_open projection, replacing an explicitly confirmed ready exact prior or an empty host. */
  replaceWithColdKernelV2(patch:Partial<DocSnapshot>,capture:()=>E,publish:(next:Scene)=>void,
      view:KernelReadProjectionV2,lease:KernelReadLeaseV2,adoption:object,current:()=>boolean,
      confirmedManagedPrior?:KernelReadProjectionV2) {
    return this.#withMutation(false,()=>{
      // Only an explicit managed or portable exact Open passes the exact prior
      // view after a native stage/read and save/discard confirmation.
      const prior=this.#kernel;
      const matching=confirmedManagedPrior && prior?.protocol===2 && prior.active &&
        prior.session===this.session && !prior.adoption && !prior.holdsAuthoring && prior.view===confirmedManagedPrior;
      if(!current()||!adoption||!this.#isEmptyHost()||
          (confirmedManagedPrior ? !matching||this.hasNonBlueprintHistory : this.hasKernelHistoryAuthority()||this.hasHistory)||
          this.#kernel?.adoption&&this.#kernel.session===this.session||
          (this.getKernelReadProjection()??this.getKernelReadProjectionV2())?.documentId===lease.documentId||
          !lease.documentId||!validReadV2(view,lease,lease.documentId)||
          Object.keys(patch).some(key=>!KERNEL_HOST_FIELDS.has(key as keyof DocSnapshot)&&
            key!=="exactRegistry"&&key!=="sceneMeshes"&&key!=="sceneCurves"))return false;
      const next=stage(this.#scene,patch,"replace");
      if(!next||next.exactRegistry||next.sceneMeshes.length||next.sceneCurves.length||
          next.cadLineReferences.length||next.sketchRectangleOwners.length||!current())return false;
      this.#history.commit(()=>this.#capture(capture),()=>publish(next),"replace");
      this.#rectanglePromotion=undefined;
      this.#kernel={protocol:2,session:this.session,active:false,holdsAuthoring:false,view,adoption};
      this.#install(next);
      return true;
    });
  }

  /** Check staged owner-bearing file data before clearing any live host UI. */
  canReplaceWithSketchRectangles(patch:Partial<DocSnapshot>) {
    return Boolean(patch.sketchRectangleOwners?.length && stage(this.#scene,patch,"replace"));
  }

  commit(patch:Partial<DocSnapshot>,capture:()=>E,publish:(next:Scene)=>void,mode:Mode="record",scope:DocumentUndoScope="full") {
    // A Bake history frame is scoped only after the caller submits its entire
    // scene/selection patch and no graph or other document metadata.
    if (scope==="bake-scene" && (mode!=="record" || Object.keys(patch).length!==BAKE_SCENE_KEYS.length ||
        !BAKE_SCENE_KEYS.every(key=>Object.prototype.hasOwnProperty.call(patch,key) && Array.isArray(patch[key])))) return false;
    // ImportGH and graph-only edits must not acquire or restore legacy geometry.
    const keys=Object.keys(patch);
    const blueprint=keys.length>0&&keys.every(key=>key==="graph"||key==="commentGroups");
    if(scope==="blueprint"&&!blueprint)return false;
    return this.#commit(patch,capture,publish,mode,undefined,undefined,blueprint?"blueprint":scope);
  }

  /** Trusted R authoring seam; the mesh is created here, never claimed by
   * inspecting an existing or opened display. Ticket is session-local. */
  createAuthoredRectangle(corners:readonly Vec3[],style:SketchRectangleStyle & {id:string},allocate:()=>string,
      capture:()=>E,publish:(patch:Partial<DocSnapshot>,next:Scene)=>void) {
    return this.#withMutation<TriMeshData|undefined>(undefined,()=>{
      const scene=this.#scene;
      if (scene.exactRegistry || scene.cadLineReferences.length || corners.length!==4 ||
          [...scene.sceneMeshes,...scene.sceneCurves].some(m=>m.id===style.id)) return;
      try {
        const owner=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/1",owners:[{
          meshId:style.id,outer:{regionId:allocate(),boundary:{corners:corners.map(({x,y,z})=>[x,y,z]),
            edgeIds:[allocate(),allocate(),allocate(),allocate()]}}} ]})[0]!;
        const mesh=buildSketchRectangleMesh(owner,style), session=this.session;
        const patch={sceneMeshes:[...scene.sceneMeshes,mesh],selectedMeshIds:[mesh.id],selectedCurveIds:[]};
        if (!this.#commitInsideMutation(patch,capture,next=>publish(patch,next),"record"))return;
        this.#authoredRectangles.set(mesh,Object.freeze({source:mesh,owner,session}));
        return mesh;
      } catch {return;}
    });
  }

  authoredRectangle(source:TriMeshData) {
    const ticket=this.#authoredRectangles.get(source),scene=this.#scene;
    if (ticket?.session!==this.session || scene.exactRegistry || scene.cadLineReferences.length ||
        scene.hiddenMeshIds.includes(source.id) || scene.deletedMeshIds.includes(source.id) ||
        scene.sceneMeshes.filter(m=>m.id===source.id).length!==1 || !scene.sceneMeshes.includes(source) ||
        scene.sketchRectangleOwners.some(o=>o.meshId===source.id) ||
        !matchesSketchRectangleDisplay(ticket.owner,source)) return;
    return ticket;
  }

  commitAuthoredRectangleDivider(ticket:AuthoredRectangleTicket,key:{scene:Scene;session:object;revision:number;marker:number},
      owners:SketchRectangleOwners,mesh:TriMeshData,capture:()=>E,publish:(patch:Partial<DocSnapshot>,next:Scene)=>void) {
    if (this.#mutating) return false;
    const scene=this.#scene;
    if (scene!==key.scene || this.session!==key.session || this.revision!==key.revision || this.marker!==key.marker ||
        this.authoredRectangle(ticket.source)!==ticket || mesh.id!==ticket.source.id) return false;
    const proposed=owners.find(o=>o.meshId===mesh.id);
    if (!proposed) return false;
    let certified:SketchRectangleOwners;
    try {
      const onlyTarget=[...scene.sketchRectangleOwners,proposed];
      certified=decodeSketchRectangleOwners({format:sketchRectangleOwnerFormat(onlyTarget),owners:onlyTarget});
    } catch {return false;}
    const owner=certified.find(o=>o.meshId===mesh.id)!;
    const patch={sceneMeshes:scene.sceneMeshes.map(m=>m===ticket.source?mesh:m),sketchRectangleOwners:certified,
      selectedMeshIds:[mesh.id],selectedCurveIds:[]};
    const wrote=this.#commit(patch,capture,next=>publish(patch,next),"record",undefined,
      {source:ticket.source,draft:ticket.owner,owner,mesh});
    if(wrote)this.#authoredRectangles.delete(ticket.source);
    return wrote;
  }

  /** Host still owns tool/profile/layer/pointer checks. The receipt binds only
   * the exact certified geometry, owner and document state, never a UI choice. */
  prepareSketchRectanglePromotion(source:TriMeshData,distance:number): SketchRectanglePromotionReceipt|undefined {
    if (this.#mutating) return;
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
    if (!this.#mutating && this.#rectanglePromotion?.receipt===receipt) this.#rectanglePromotion=undefined;
  }

  commitSketchRectanglePromotion(
    receipt:SketchRectanglePromotionReceipt,capture:()=>E,publish:(patch:Partial<DocSnapshot>,next:Scene)=>void,
  ) {
    if (this.#mutating) return false;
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

  #travel(direction:"undo"|"redo", capture:()=>E, restore:(extra:E,scope:DocumentUndoScope)=>void) {
    return this.#withMutation(false,()=>this.#travelInsideMutation(direction,capture,restore));
  }

  #travelInsideMutation(direction:"undo"|"redo", capture:()=>E, restore:(extra:E,scope:DocumentUndoScope)=>void) {
    if(this.canTravelNativeAnnotations(direction)){
      const anchor=this.#annotationAnchor()!;
      return this.#annotationHistory.travel(anchor,direction,capture,extra=>{
        this.#history.commit(()=>this.#capture(capture,"annotations"),()=>restore(extra,"annotations"),"update");
      });
    }
    if(this.hasKernelHistoryAuthority()&&!this.canTravelBlueprint(direction))return false;
    let next=this.#scene;
    const changed=this.#history[direction](target=>this.#capture(capture,target.scope),frame=>{
      if(frame.scope!=="blueprint")next=detached(frame.scene);
      restore(frame.extra,frame.scope);
    });
    if (changed) this.#install(next);
    return changed;
  }
  undo(capture:()=>E,restore:(extra:E,scope:DocumentUndoScope)=>void) { return this.#travel("undo",capture,restore); }
  redo(capture:()=>E,restore:(extra:E,scope:DocumentUndoScope)=>void) { return this.#travel("redo",capture,restore); }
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
