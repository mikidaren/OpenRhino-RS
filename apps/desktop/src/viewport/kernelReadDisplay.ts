import {PencilCurveBatch} from "./pencilCurveBatch";
import {mountExactControlGripsV2,type ExactControlGripPortV2} from "./exactControlGripsV2";
import {ExactSurfaceAnalysisV2} from "./exactSurfaceAnalysisV2";
import {indexedCurveCandidates,registerCurvePickIndex} from "./curvePickSpatialIndex";
import {ExactCadBodyPickIndex} from "./exactCadBodyPickIndex";
import {mountNativeTrianglePickV2} from "./nativeTrianglePickV2";
import {ExactCadBodyBatch} from "./exactCadBodyBatch";
import {renderNativeLodV2,type NativeLodViewV2,type NativeLodPairV2} from "./nativeDisplayLodV2";
import {ExactCadCurveBatch} from "./exactCadCurveBatch";
import {ExactPointResidentsV2,type ExactPointPickV2} from "./exactPointResidentsV2";
import {collectExactCurveHits,perspectiveLineThresholdAtDepth,type ExactCurvePickAperture} from "./exactCurvePickV2";
import {createNativeGhostSurfaceV2,createNativeGhostWireV2,mountNativeBatchGhostV2,type NativeBatchGhostV2} from "./nativeBatchGhostV2";
import * as THREE from "three";
import {visibleNativeClipPrimitiveV2,sameNativeClipPlanesV2} from "./nativeClipVisibilityV2";
import {exactGroupEntityIdsV2,exactGroupPickSetsV2} from "../app/exactGroupEditV2";
import {collectExactSubMarquee} from "./exactSubMarquee";
import {frontEdgeIndex,frontNativeVertex,localSelectionOverlay} from "./kernelLocalSelectionV2";
import {marqueeRectFromState,computeMarqueeCurveSelection,type MarqueeState} from "./marqueeSelect";
import {meshMarqueeTest} from "./marqueeMesh";
import type {PaneRect} from "./osnap";
import type {DisplayMode} from "../types/blueprint";
import {styleExactPresentation} from "./exactDisplayModes";
import {applyEditVeilToMaterial,buildEditContextBox} from "./editIsolationStyle";
import {nativeDocumentDisplayV2,type ExactNativeBlockHitV2} from "./nativeDocumentDisplayV2";
import type {KernelDisplayPick,KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";
import type {KernelDisplayPickV2,KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelReadLeaseV2,KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import type {ExactBatchSelectionV2} from "../app/exactBatchTargetsV2";
import {bindKernelViewportV2,buildKernelViewportResidentV2} from "../app/kernelViewportV2";

type DisplayDecoration={surface:(id:string)=>THREE.Material|undefined;clip:(planes:THREE.Plane[])=>void;dispose:()=>void};
export type KernelViewportBinding=Readonly<{
  view:KernelReadProjection;
  resolve:(cache:KernelRenderCache,kind:"face"|"edge",index:number)=>KernelDisplayPick|undefined;
  picked:(pick:KernelDisplayPick)=>void;
}>;

export type ExactNativeBlockPickV2=NonNullable<ExactNativeBlockHitV2["pick"]>;
export type KernelViewportV2Binding=ReturnType<typeof bindKernelViewportV2> & Readonly<{
  controls?:ExactControlGripPortV2;
  orderedPicking?:boolean;componentPicking?:"edge"|"face";exclusiveComponentPicking?:boolean;nativePreview?:NativeBatchGhostV2&{trimSources?:readonly string[]};
  retainSelection?:(display:KernelReadDisplay,binding:KernelViewportV2Binding)=>void;
  picked:(pick:KernelDisplayPickV2,intent:"body"|"subObject",extend?:boolean,groupHits?:ExactMarqueeSelectionV2)=>void;
  blockEdit?:Readonly<{readLease:ReadCurveLease;picked:(pick:ExactNativeBlockPickV2)=>boolean}>;
  groupEdit?:Readonly<{current(view:KernelReadProjectionV2):string|undefined;doubleClick(view:KernelReadProjectionV2):boolean}>;
  pickedComponents?:(picks:readonly KernelDisplayPickV2[],mode?:"add"|"remove"|"replace")=>void;
  blocked?:()=>void;
  curve?: Readonly<{readLease:ReadCurveLease;selected?:ExactCurvePickV2;
    picked:(pick:ExactCurvePickV2,point?:ExactCurveHitV2["point"],groupHits?:ExactMarqueeSelectionV2)=>void;
    hovering?:()=>boolean;hover?:(hit?:ExactCurveHitV2)=>void;
    preview?:import("../app/exactCornerToolV2").ExactCornerPreviewV2}>;
}>;

type Resident={surface:THREE.Mesh;wire:THREE.LineSegments;dispose:()=>void}
  & ({version:1;cache:KernelRenderCache}|{version:2;cache:KernelRenderCacheV2;root:THREE.Group});
type BodyResident=Extract<Resident,{version:2}>;
/** An exact standalone curve address, never a B-Rep body or a shell edge. */
export type ExactCurvePickV2 = KernelReadLeaseV2&Readonly<{kind:"curve";entityId:string}>;
export type ExactCurveHitV2=Readonly<{pick:ExactCurvePickV2;point:Readonly<{x:number;y:number;z:number}>}>;
export type ExactMarqueeSelectionV2 = Readonly<{
  bodies:readonly KernelDisplayPickV2[];
  curves:readonly ExactCurvePickV2[];points?:readonly ExactPointPickV2[];
  /** Actual root occurrence IDs, never definition members or geometry authority. */
  drawingOccurrences?:readonly string[];drawingOccurrenceProof?:()=>boolean;
}>;
export type ExactRootSelectionFilterV2="all"|"curve"|"point"|"body"|"instance";
export type ExactRootSelectionPurposeV2=Readonly<{matches?:(id:string,kind:"body"|"curve"|"point"|"instance")=>boolean}>;
// Only the renderer can attest that these exact occurrence IDs were eligible
// in this command's current mounted view. Plain string lists or copied hit
// records never acquire command selection authority.
const rootOccurrenceProofs=new WeakMap<ExactMarqueeSelectionV2,{binding:KernelViewportV2Binding;current:()=>boolean}>();
export function ownsExactRootOccurrenceSelectionV2(binding:KernelViewportV2Binding,hits:ExactMarqueeSelectionV2):boolean{
  if(!hits.drawingOccurrences?.length)return true;
  const proof=rootOccurrenceProofs.get(hits);
  return proof?.binding===binding&&proof.current();
}
export type ExactRootSelectionResultV2={kind:"ready";hits:ExactMarqueeSelectionV2;skippedGroupSeeds?:number}|{kind:"refused";reason:string};
type ReadCurveLease = ()=>KernelReadLeaseV2|undefined;
type CurveResident = {cache:KernelCurveRenderCacheV2;wire:THREE.Line;resting:THREE.Material;locked:boolean};
type CurvePickProof = {view:KernelReadProjectionV2;resident:CurveResident;clipEpoch:number;wholeRoot:boolean};
type PickResult<T> = Readonly<{claimed:true;pick?:T}>;
type PickResultV2 = PickResult<KernelDisplayPickV2> & Readonly<{point?:THREE.Vector3;normal?:THREE.Vector3}>;
const claim=Object.freeze({claimed:true as const});
const identityPlacement=new THREE.Matrix4();
const positions=(rows:KernelRenderCache["positions"])=>new THREE.Float32BufferAttribute(rows.flatMap(p=>[...p]),3);
type BufferRows=KernelRenderCacheV2["positions"];
function sameRows(a:BufferRows,b:BufferRows) {
  if(a===b)return true;
  if(a.length!==b.length)return false;
  for(let i=0;i<a.length;i++){
    const p=a[i],q=b[i];
    if(p!==q&&(p[0]!==q[0]||p[1]!==q[1]||p[2]!==q[2]))return false;
  }
  return true;
}
function sameIndices(a:readonly number[],b:readonly number[]) {
  if(a===b)return true;
  if(a.length!==b.length)return false;
  for(let i=0;i<a.length;i++)if(a[i]!==b[i])return false;
  return true;
}
function sameBodyBuffers(a:KernelRenderCacheV2,b:KernelRenderCacheV2){
  return a===b||sameIndices(a.indices,b.indices)&&sameRows(a.positions,b.positions)&&
    sameRows(a.normals,b.normals)&&sameRows(a.edges,b.edges);
}
type Xyz=KernelDisplayPlacementV2["origin"];
const samePosition=(a:Xyz,b:Xyz)=>a===b||a.x===b.x&&a.y===b.y&&a.z===b.z;
const sameBasis=(a:KernelDisplayPlacementV2,b:KernelDisplayPlacementV2)=>
  a===b||samePosition(a.x_axis,b.x_axis)&&samePosition(a.y_axis,b.y_axis)&&samePosition(a.normal,b.normal);

const visible=(o:THREE.Object3D):boolean=>o.visible&&(!o.parent||visible(o.parent));
const materialVisible=(o:THREE.Object3D)=>{
  const mat=(o as THREE.Mesh).material;
  return !mat||(Array.isArray(mat)?mat.some(m=>m.visible):mat.visible);
};
const objectVisible=(o:THREE.Object3D)=>visible(o)&&materialVisible(o);
function withinClip(camera:THREE.Camera,point:THREE.Vector3) {
  const z=point.clone().project(camera).z;
  return Number.isFinite(z)&&z>=-1&&z<=1;
}

/** Dedicated renderer presentation. None of these Three allocations are authoring inputs. */
export class KernelReadDisplay {
  readonly group=new THREE.Group();
  #bodyBatch=new ExactCadBodyBatch(this.group);
  #curveBatch=new ExactCadCurveBatch(this.group);
  #surfaceAnalysis:ExactSurfaceAnalysisV2;
  constructor(private readonly onAnalysisPaint?:()=>void){
    this.#surfaceAnalysis=new ExactSurfaceAnalysisV2(onAnalysisPaint);
  }
  renderBodies<T>(draw:()=>T,presentation?:NativeLodViewV2,
    occlusion?:(pairs:readonly NativeLodPairV2[],draw:()=>T)=>T,demandCamera?:THREE.Camera):T {
    if((this.#mode!=="shaded"&&this.#mode!=="concept")||this.#wire.clippingPlanes?.length||
       this.#nativeGhost||this.#activeMasks.size||this.#isolationScope)return draw();
    return this.#bodyBatch.render(this.#bodyById,()=>{
      const pairs=this.#native?.lodPairs();
      const hoverUuid=this.#componentHover&&this.#bodyById.get(this.#componentHover.pick.bodyId)?.surface.uuid;
      const protectedId=(id:string)=>id===hoverUuid||this.#lodProtectedSources.has(id);
      const protect=(surface:THREE.Mesh)=>surface.material===this.#selectedSurface||protectedId(surface.uuid)||
        ((!!hoverUuid||this.#lodProtectedSources.size>0)&&
          (surface.userData.exactBodyBatchSources as readonly string[]|undefined)?.some(protectedId)===true);
      const render=()=>((presentation?.navigation||presentation?.selectedOccurrences)&&this.#native)?this.#native.renderSelected(draw):draw();
      const submit=()=>occlusion?occlusion(this.#bodyBatch.tilePairs.filter(pair=>!protect(pair.surface)),render):render();
      return renderNativeLodV2(this.#bodyBatch.lodPairs,presentation,protect,()=>
        pairs?.length?renderNativeLodV2(pairs,presentation,protect,submit,this.group):submit(),this.group,
        surface=>this.#wholeSelectionNavigationEditable&&this.#exactSelectionResting.size>1&&surface.material===this.#selectedSurface&&
          surface.uuid!==hoverUuid&&(!hoverUuid||!(surface.userData.exactBodyBatchSources as readonly string[]|undefined)?.includes(hoverUuid))&&
          !this.#selectedSubdCageSources.has(surface.uuid)&&(!this.#selectedSubdCageSources.size||
            !(surface.userData.exactBodyBatchSources as readonly string[]|undefined)?.some(id=>this.#selectedSubdCageSources.has(id))));
    },demandCamera);
  }
  renderCurves<T>(draw:()=>T):T {
    if(this.#wire.clippingPlanes?.length||this.#nativeGhost||this.#cornerWire||this.#activeMasks.size)return draw();
    return this.#curveBatch.render(()=>this.#curveWires.map(row=>row.wire),draw);
  }
  #frame?:KernelReadProjection;
  #frameV2?:KernelReadProjectionV2;
  #native?:ReturnType<typeof nativeDocumentDisplayV2>;
  #residents:Resident[]=[];
  #legacyResidents:Extract<Resident,{version:1}>[]=[];
  #curveWires:CurveResident[]=[];
  #curveIndexWires:THREE.Line[]=[];
  #curveByWire=new Map<THREE.Line,CurveResident>();
  #cornerWire?:THREE.Line;
  #controlGrips?:ReturnType<typeof mountExactControlGripsV2>;
  setControlGrips(port?:ExactControlGripPortV2){
    this.#controlGrips?.dispose();this.#controlGrips=undefined;
    if(port?.current()&&port.view===this.#frameV2)this.#controlGrips=mountExactControlGripsV2(this.group,port);
  }
  #nativeGhost?:ReturnType<typeof mountNativeBatchGhostV2>;
  // Pin the actual default translucent preview programs to this renderer's
  // lifetime. Scratch geometry is never mounted or uploaded.
  #nativeGhostShaderSeed?:{surface:THREE.MeshStandardMaterial;wire:THREE.LineBasicMaterial};
  #nativeGhostSurface?:{view:KernelReadProjectionV2;lease:NativeBatchGhostV2["lease"];bodyId:string;material:THREE.MeshStandardMaterial};
  #disposeNativeGhostSurface(){
    this.#nativeGhostSurface?.material.dispose();this.#nativeGhostSurface=undefined;
  }
  #wholeSelectionNavigationEditable=true;
  #selectedSubdCageSources=new Set<string>();
  #bodyById=new Map<string,BodyResident>();
  #bodyPickIndex?:ExactCadBodyPickIndex<BodyResident>;
  #activeMasks=new Map<THREE.Object3D,()=>void>();
  #retireUnionMask?:()=>void;
  #bodyBounds=new Map<string,{basis:THREE.Matrix3;offsets:THREE.Box3}>();
  #curveById=new Map<string,CurveResident>();
  #highlightedCurves=new Set<CurveResident>();
  #trimMaskedCurves=new Set<CurveResident>();
  // Keep original geometry ray-pickable while the detached Rust survivors
  // are painted instead. This material writes neither color nor depth.
  #trimMaskMaterial=new THREE.LineBasicMaterial({colorWrite:false,depthWrite:false});
  #curvePickProofs=new WeakMap<ExactCurvePickV2,CurvePickProof>();
  #curveClipEpoch=0;
  #clipProofPlanes:THREE.Plane[]=[];
  #commandSelectionEpoch=0;
  #exactSelectionResting=new Map<Resident,{surface:THREE.Material|THREE.Material[];wire:THREE.Material|THREE.Material[]}>();
  #isolationRestingBodies=new Map<BodyResident,{surface:THREE.Material|THREE.Material[];wire:THREE.Material|THREE.Material[];clones:THREE.Material[]}>();
  #isolationRestingCurves=new Map<CurveResident,{material:THREE.Material|THREE.Material[];clones:THREE.Material[]}>();
  #isolationBox?:THREE.LineSegments;
  #isolationScope?:{entityIds:ReadonlySet<string>;instanceIds:ReadonlySet<string>};
  #localOverlays:THREE.Group[]=[];
  #lodProtectedSources=new Set<string>();
  #componentHover?:{pick:KernelDisplayPickV2;overlay:THREE.Group};
  #componentHoverRoot=new THREE.Group();
  #componentHoverWire=new THREE.LineBasicMaterial({color:0x11bde8});
  #componentHoverFace=new THREE.MeshBasicMaterial({color:0x11bde8,transparent:true,opacity:.30,side:THREE.DoubleSide,depthWrite:false,polygonOffset:true,polygonOffsetFactor:-2,polygonOffsetUnits:-2});
  #localFace=new THREE.MeshBasicMaterial({color:0xffae28,transparent:true,opacity:.47,side:THREE.DoubleSide,depthWrite:false,polygonOffset:true,polygonOffsetFactor:-2,polygonOffsetUnits:-2});
  #surface=new THREE.MeshStandardMaterial({color:0xbbc7da,roughness:0.75,side:THREE.DoubleSide});
  #wire=new THREE.LineBasicMaterial({color:0x3a4658});
  #curve=new THREE.LineBasicMaterial({color:0x3a4658});
  readonly pencilBatch=new PencilCurveBatch(this.group,this.#curve);
  #mode:DisplayMode="shaded";
  #selectedSurface=new THREE.MeshStandardMaterial({color:0xffd43b,roughness:.75,emissive:0x4d3b00,emissiveIntensity:.65,side:THREE.DoubleSide});
  #selectedVertex=new THREE.PointsMaterial({color:0xffd43b,size:8,sizeAttenuation:false});
  #selectedWire=new THREE.LineBasicMaterial({color:0xffd43b});
  #selectedCurveWire=new THREE.LineBasicMaterial({color:0xffd43b});
  #cornerPreviewWire=new THREE.LineBasicMaterial({color:0x11bde8});

  readonly pointDisplay=new ExactPointResidentsV2(this.group,this.#curve.color,this.#selectedCurveWire.color);
  pickPointV2(view:KernelReadProjectionV2,read:ReadCurveLease,ray:THREE.Raycaster,camera:THREE.Camera,ordinary:THREE.Object3D[],radius:number){
    return this.pointDisplay.pick(view,read,ray,camera,radius,[...this.#residents.map(r=>r.surface),
      ...(this.#native?.occluders??[]),...this.#curveWires.map(r=>r.wire),...ordinary]);
  }

  /** Compile just the actual resting CAD materials, with no model entity,
   * draw or temporary scene insertion. The empty attributes match the
   * resident shader signature; no geometry buffer is uploaded. */
  primeDefaultCadPrograms(renderer:Pick<THREE.WebGLRenderer,"compile">,camera:THREE.Camera,scene:THREE.Scene){
    const scratch=new THREE.Group();
    const faces=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([],3))
      .setAttribute("normal",new THREE.Float32BufferAttribute([],3)).setIndex([]);
    const edges=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([],3));
    const surface=new THREE.Mesh(faces,this.#surface);surface.castShadow=true;surface.receiveShadow=true;
    this.#nativeGhostShaderSeed??={surface:createNativeGhostSurfaceV2(),wire:createNativeGhostWireV2()};
    const seed=this.#nativeGhostShaderSeed;
    seed.surface.clippingPlanes=this.#wire.clippingPlanes;seed.wire.clippingPlanes=this.#wire.clippingPlanes;
    const previewSurface=new THREE.Mesh(faces,seed.surface);previewSurface.castShadow=true;previewSurface.receiveShadow=true;
    scratch.add(surface,new THREE.LineSegments(edges,this.#wire),new THREE.LineSegments(edges,this.#curve),
      previewSurface,new THREE.LineSegments(edges,seed.wire));
    try{renderer.compile(scratch,camera,scene);}
    finally{faces.dispose();edges.dispose();scratch.clear();}
  }

  setMode(mode:DisplayMode) {
    if(this.#mode===mode)return;
    this.#curveBatch.invalidate();
    this.#retireUnionMask?.();
    this.#mode=mode;
    this.#bodyBatch.invalidate();
    styleExactPresentation(this.#surface,mode,"surface");
    // Rendered uses the existing physically lit scene, with less diffuse
    // roughness than engineering Shaded on documents without a material.
    this.#surface.roughness=mode==="rendered"?.42:.75;
    styleExactPresentation(this.#wire,mode,"edge");
    styleExactPresentation(this.#curve,mode,"curve");
    styleExactPresentation(this.#selectedSurface,mode,"selectionSurface");
    styleExactPresentation(this.#selectedWire,mode,"selectionEdge");
    styleExactPresentation(this.#selectedCurveWire,mode,"selectionEdge");
    this.#native?.setMode(mode);
    this.#surfaceAnalysis.sync(mode,this.#frameV2,this.#bodyById.values());
    if(this.#isolationScope&&this.#frameV2)this.setEditIsolationV2(this.#frameV2,this.#isolationScope);
  }

  #decoration?:DisplayDecoration;
  #visibility?:import('../scenes/model').Visibility;
  sync(view:KernelReadProjection|undefined,viewV2?:KernelReadProjectionV2,visibility?:import('../scenes/model').Visibility & {mountDisplay?:(root:THREE.Group)=>DisplayDecoration}) {
    const changed=this.#visibility!==visibility;
    this.#visibility=visibility;
    if(!changed&&this.#frame===view&&this.#frameV2===viewV2)return;
    this.#curveBatch.invalidate();
    const prior=this.#frameV2;
    const exactChanged=changed||prior!==viewV2;
    // Resident identity is presentation only. Reused buffers never retain
    // a previous frame's gesture receipts, overlays, or transient masks.
    if(exactChanged){
      this.#retireUnionMask?.();
      this.#commandSelectionEpoch++;
      this.setControlGrips();
      this.setNativeBatchGhost();this.#disposeNativeGhostSurface();
      this.setCornerPreview();
      this.setComponentHoverV2();this.#componentHoverRoot.removeFromParent();
      this.setExactSelectionV2(undefined);
      this.setExactCurveHighlightV2();
      this.setEditIsolationV2(undefined);
      for(const restore of this.#activeMasks.values())restore();
    }
    const reuse=!!prior&&!!viewV2&&prior.documentId===viewV2.documentId&&prior.revision<=viewV2.revision;
    const graphChanged=exactChanged&&(changed||!reuse||prior?.documentGraph!==viewV2?.documentGraph);
    if(graphChanged){
      this.#decoration?.dispose();
      const mount=visibility?.mountDisplay;
      this.#decoration=viewV2&&mount?.(this.group);
      this.#decoration?.clip(this.#wire.clippingPlanes??[]);
      const graph=viewV2?.documentGraph;
      if(graph?.status==="ready"&&reuse&&this.#native)this.#native.sync(graph,visibility);
      else{
        this.#native?.dispose();
        this.#native=graph?.status==="ready"?nativeDocumentDisplayV2(graph,this.#surface,this.#wire,this.#mode,visibility):undefined;
        if(this.#native){
          this.group.add(this.#native.root);
          this.#native.root.updateWorldMatrix(true,true);
        }
      }
    }
    if(this.#frame!==view)this.#syncLegacy(view);
    this.#frameV2=viewV2;
    if(exactChanged){
      this.#syncExact(viewV2?.documentGraph?.status==="unavailable"?undefined:viewV2,reuse,graphChanged);
      this.#surfaceAnalysis.sync(this.#mode,viewV2,this.#bodyById.values());
    }
    this.#residents=[...this.#legacyResidents,...this.#bodyById.values()];
    this.#frame=view;
  }

  #syncLegacy(view:KernelReadProjection|undefined) {
    for(const resident of this.#legacyResidents)resident.dispose();
    this.#legacyResidents=[];
    for(const cache of view?.caches??[]) {
      const faces=new THREE.BufferGeometry();
      faces.setAttribute("position",positions(cache.positions));
      faces.setAttribute("normal",positions(cache.normals));
      faces.setIndex([...cache.indices]); // preserve Rust triangle ordinal
      const edges=new THREE.BufferGeometry();
      edges.setAttribute("position",positions(cache.edges)); // preserve Rust segment ordinal
      const surface=new THREE.Mesh(faces,this.#surface),wire=new THREE.LineSegments(edges,this.#wire);
      this.group.add(surface,wire);
      surface.updateWorldMatrix(true,false); wire.updateWorldMatrix(false,false);
      this.#legacyResidents.push({version:1,cache,surface,wire,dispose:()=>{
        this.group.remove(surface,wire);
        faces.dispose();edges.dispose();
      }});
    }
  }

  #syncExact(view:KernelReadProjectionV2|undefined,reuse:boolean,graphChanged:boolean) {
    if(!reuse)this.#bodyBatch.dispose();
    else if(graphChanged)this.#bodyBatch.invalidate();
    // Graph/style refresh and child events retain their original invalidation.
    // Unchanged native buffers/placement need neither a second picker scan nor
    // a draw tile preparation pass on a read-only revision.
    const pickChanges=reuse&&this.#bodyPickIndex?new Set<string>():undefined;
    const nextBodies=new Map<string,BodyResident>(),nextCurves=new Map<string,CurveResident>();
    const planes=this.#wire.clippingPlanes;
    this.pointDisplay.sync(view,id=>this.#native?.modelStyle(id));
    this.pointDisplay.clipping(planes??[]);
    for(const cache of view?.caches??[]) {
      const id=cache.bodyId, old=reuse?this.#bodyById.get(id):undefined;
      let row=old&&sameBodyBuffers(old.cache,cache)?old:undefined;
      if(!row||graphChanged){
        const style=this.#native?.modelStyle(id);
        const surface=style?this.#native!.material(style,true):this.#surface;
        const wire=style?this.#native!.material(style,false):this.#wire;
        surface.clippingPlanes=planes;wire.clippingPlanes=planes;
        if(row){
          row.surface.material=surface;row.wire.material=wire;
        }else{
          const item=buildKernelViewportResidentV2(cache,surface,wire);
          if(!item)continue;
          row={version:2,...item};mountNativeTrianglePickV2(item.surface);this.group.add(item.root);
        }
        row.surface.geometry.clearGroups();
        const tint=this.#decoration?.surface(id);
        if(tint)row.surface.material=tint;
        else this.#native?.bindFaces(row.surface,cache,surface);
        row.root.visible=!style?.hidden;
      }
      if(row!==old){
        pickChanges?.add(id);
        row.root.updateWorldMatrix(true,true);
        this.#measureBody(id,row.surface);
      }else{
        const a=row.cache.placement,b=cache.placement;
        const basisChanged=!sameBasis(a,b);
        if(basisChanged||!samePosition(a.origin,b.origin)){
          pickChanges?.add(id);
          this.#bodyBatch.invalidate();
          const {origin:o,x_axis:x,y_axis:y,normal:z}=b;
          row.root.matrix.set(x.x,y.x,z.x,o.x,x.y,y.y,z.y,o.y,x.z,y.z,z.z,o.z,0,0,0,1);
          row.root.updateWorldMatrix(true,true);
          if(basisChanged)this.#measureBody(id,row.surface);
        }
      }
      row.cache=cache; // ray ordinals must resolve through the current immutable frame
      nextBodies.set(id,row);
    }
    for(const [id,old] of this.#bodyById)if(nextBodies.get(id)!==old){
      old.dispose();
      if(!nextBodies.has(id)){
        pickChanges?.add(id);
        this.#bodyBounds.delete(id);
      }
    }
    this.#bodyById=nextBodies;
    if(!reuse||nextBodies.size<128)this.#bodyPickIndex=undefined;
    else if(pickChanges)this.#bodyPickIndex?.reconcile(nextBodies,pickChanges);

    for(const cache of view?.curveCaches??[]) {
      const id=cache.entityId, old=reuse?this.#curveById.get(id):undefined;
      let row=old&&old.cache.representation===cache.representation&&sameRows(old.cache.positions,cache.positions)?old:undefined;
      if(!row||graphChanged){
        const style=this.#native?.modelStyle(id);
        const resting=style?this.#native!.material(style,false,true):this.#curve;
        resting.clippingPlanes=planes;
        if(row){
          row.resting=resting;
          row.wire.material=resting;
          row.locked=!!style?.locked;
        }else{
          const geometry=new THREE.BufferGeometry().setAttribute("position",positions(cache.positions));
          const wire=cache.representation==="line"?new THREE.LineSegments(geometry,resting):new THREE.Line(geometry,resting);
          row={cache,wire,resting,locked:!!style?.locked};this.group.add(wire);
        }
        row.wire.visible=!style?.hidden;
      }
      const origin=cache.placement.origin; // curve display axes are certified world-aligned
      if(row!==old||!samePosition(row.cache.placement.origin,origin)){
        row.wire.position.set(origin.x,origin.y,origin.z);
        row.wire.updateWorldMatrix(true,false);
      }
      row.cache=cache;
      nextCurves.set(id,row);
    }
    for(const [id,old] of this.#curveById)if(nextCurves.get(id)!==old){
      old.wire.removeFromParent();old.wire.geometry.dispose();
    }
    this.#curveById=nextCurves;this.#curveWires=[...nextCurves.values()];
    this.pencilBatch.sync(this.#curveWires);
    this.#curveIndexWires=this.#curveWires.map(row=>row.wire);
    this.#curveByWire=new Map(this.#curveWires.map(row=>[row.wire,row]));
    const display=this;
    registerCurvePickIndex(this.#curveIndexWires,{get current(){return display.#curveIndexWires;}});
    if(graphChanged){
      if(planes?.length)this.#native?.setClipping(planes);
      this.#native?.pruneMaterials([
        ...[...nextBodies.values()].flatMap(row=>[...(Array.isArray(row.surface.material)?row.surface.material:[row.surface.material]),...(Array.isArray(row.wire.material)?row.wire.material:[row.wire.material])]),
        ...[...nextCurves.values()].map(row=>row.resting)
      ]);
    }
  }

  clip(planes:THREE.Plane[]) {
    this.#surfaceAnalysis.clipping(planes);
    if(this.#wire.clippingPlanes!==planes)this.#curveBatch.invalidate();
    if(planes!==this.#wire.clippingPlanes&&(planes.length||this.#wire.clippingPlanes?.length))this.#retireUnionMask?.();
    if(!sameNativeClipPlanesV2(this.#clipProofPlanes,planes)){
      this.#curveClipEpoch++;
      this.#commandSelectionEpoch++;
      this.#clipProofPlanes=planes.map(p=>p.clone());
    }
    this.#nativeGhost?.clipping(planes);
    this.#surface.clippingPlanes=planes;
    this.pointDisplay.clipping(planes);
    this.#wire.clippingPlanes=planes;
    this.#curve.clippingPlanes=planes;
    this.#selectedCurveWire.clippingPlanes=planes;
    this.#cornerPreviewWire.clippingPlanes=planes;
    this.#localFace.clippingPlanes=planes;
    this.#selectedSurface.clippingPlanes=planes;
    this.setComponentHoverV2();this.#componentHoverWire.clippingPlanes=planes;this.#componentHoverFace.clippingPlanes=planes;
    this.#selectedWire.clippingPlanes=planes;this.#selectedVertex.clippingPlanes=planes;
    this.#native?.setClipping(planes);
    this.#decoration?.clip(planes);
    if(planes.length)this.setExactCurveHighlightV2();
  }

  pick(binding:KernelViewportBinding,ray:THREE.Raycaster,camera:THREE.Camera,
       ordinary:THREE.Object3D[],allow:boolean,edgeRadius:number):PickResult<KernelDisplayPick>|undefined {
    const hit=this.#hit(ray,camera,ordinary,edgeRadius,r=>allow&&r.version===1&&this.#frame===binding.view);
    if(!hit||!("resident" in hit))return hit;
    const {resident,kind,index}=hit;
    if(resident.version!==1)return claim;
    const pick=binding.resolve(resident.cache,kind,index);
    return pick?.documentId===binding.view.documentId&&pick.revision===binding.view.revision?{claimed:true,pick}:claim;
  }

  pickV2(binding:KernelViewportV2Binding,ray:THREE.Raycaster,camera:THREE.Camera,
         ordinary:THREE.Object3D[],allow:boolean,edgeRadius:number,pencilPick=false,aperture?:ExactCurvePickAperture):PickResultV2|undefined {
    // The cursor ray must still identify a single surface. A second native
    // sheet meeting its edge at equal depth does not hide the joint.
    const touching=pencilPick?(object:THREE.Object3D)=>this.#residents.some(r=>r.version===2&&r.surface===object):undefined;
    const hit=this.#hit(ray,camera,ordinary,edgeRadius,r=>allow&&r.version===2&&!this.#native?.modelStyle(r.cache.bodyId)?.locked&&this.#frameV2===binding.view,true,touching,binding.componentPicking==="edge"?aperture:undefined);
    if(!hit||!("resident" in hit))return hit;
    const {resident,kind,index}=hit;
    if(resident.version!==2)return claim;
    if(edgeRadius>0&&!binding.componentPicking&&resident.cache.topologyVertices?.length){
      const outside=[...ordinary,...(this.#native?.occluders??[])].filter(objectVisible);
      const blockers=(probe:THREE.Raycaster)=>[...this.#surfacesOnRay(probe),...outside];
      const v=frontNativeVertex(resident.cache,resident.surface,hit.hit.point,ray,camera,edgeRadius,blockers,touching);
      if(v){
        const pick=binding.resolve(resident.cache,"vertex",v.index);
        return pick?{claimed:true,pick,point:v.point}:claim;
      }
    }
    if(binding.componentPicking==="edge"&&kind!=="edge")return claim;
    if(binding.componentPicking==="face"&&kind!=="face")return claim;
    const pick=binding.resolve(resident.cache,kind,index);
    if(!pick)return claim;
    const point=hit.hit.point;
    // A display normal is for pointer projection, never the authored face's edit authority.
    const normal=hit.hit.face?.normal.clone().applyNormalMatrix(new THREE.Matrix3().getNormalMatrix(resident.surface.matrixWorld));
    return {claimed:true,pick,point,normal};
  }

  /** A clipped whole-root click is an independent renderer proof. It never
   * mints a face/edge/vertex receipt and does not reuse a previously hit ID. */
  clippedRootPickingV2(){return !!this.#wire.clippingPlanes?.length;}
  pickClippedRootV2(binding:KernelViewportV2Binding,ray:THREE.Raycaster,camera:THREE.PerspectiveCamera|THREE.OrthographicCamera,
      ordinary:THREE.Object3D[],pixelWorld:number,paneHeight:number,allowBody:(id:string)=>boolean,
      allowCurve:(id:string)=>boolean,allowPoint:(id:string)=>boolean):PickResult<ExactMarqueeSelectionV2>|undefined{
    const {view}=binding,read=binding.curve?.readLease,planes=this.#wire.clippingPlanes??[];
    if(!planes.length||!read||!this.#currentCurveView(view,read)||binding.componentPicking||binding.orderedPicking||this.#activeMasks.size)return;
    const root=(id:string):PickResult<ExactMarqueeSelectionV2>=>{
      const result=this.selectLooseRootsV2(binding,"all",allowBody,allowCurve,allowPoint,new Set([id]),{});
      if(result.kind!=="ready")return claim;
      const h=result.hits;
      if(!h.bodies.length&&!h.curves.length&&!h.points?.length&&!h.drawingOccurrences?.length)return claim;
      return {claimed:true,pick:h.drawingOccurrences?.length?{...h,drawingOccurrenceProof:()=>ownsExactRootOccurrenceSelectionV2(binding,h)}:h};
    };
    const point=this.pointDisplay.pick(view,read,ray,camera,5*pixelWorld,[...this.#residents.map(r=>r.surface),
      ...(this.#native?.occluders??[]),...this.#curveWires.map(r=>r.wire),...ordinary],true);
    if(point)return point.pick?root(point.pick.entityId):claim;
    const curve=this.pickExactCurveV2(view,read,ray,camera,ordinary,true,8*pixelWorld,{px:8,paneHeight},true);
    if(curve)return curve.pick?root(curve.pick.entityId):claim;
    const block=this.#native?.pickInstance(ray,camera,[...this.#residents.map(r=>r.surface),
      ...this.#curveWires.map(r=>r.wire),...ordinary],5*pixelWorld,true);
    if(block)return block.pick?root(block.pick.instanceId):claim;
    const visibleHit=(h:THREE.Intersection)=>withinClip(camera,h.point)&&planes.every(p=>p.distanceToPoint(h.point)>=-1e-9);
    const residents=this.#surfaceRowsOnRay(ray),hits=ray.intersectObjects(residents.map(r=>r.surface),false).filter(visibleHit),hit=hits[0];
    if(!hit)return;
    const epsilon=Math.max(1e-6,hit.distance*1e-7);
    const blocker=ray.intersectObjects([...ordinary,...(this.#native?.occluders??[])].filter(objectVisible),false)
      .find(h=>visibleHit(h)&&h.distance<=hit.distance+epsilon);
    if(blocker)return blocker.distance<hit.distance-epsilon?undefined:claim;
    const row=residents.find(r=>r.surface===hit.object);
    if(row?.version!==2||hits.slice(1).some(h=>h.object!==hit.object&&h.distance<=hit.distance+epsilon))return claim;
    return root(row.cache.bodyId);
  }

  /** Hover feedback is presentation only. The click re-picks and authenticates
   * its own native topology ID; this marker is never an edit receipt. */
  setComponentHoverV2(binding?:KernelViewportV2Binding,pick?:KernelDisplayPickV2) {
    const old=this.#componentHover;
    if(old&&binding?.view===this.#frameV2&&pick&&old.pick.bodyId===pick.bodyId&&old.pick.kind===pick.kind&&old.pick.id===pick.id)return;
    if(old){old.overlay.removeFromParent();for(const child of old.overlay.children)(child as THREE.Mesh).geometry.dispose();this.#componentHover=undefined;this.onAnalysisPaint?.();}
    if(!binding||binding.view!==this.#frameV2||!pick||pick.kind!==binding.componentPicking)return;
    const row=this.#bodyById.get(pick.bodyId);
    if(!row||!objectVisible(row.surface)||this.#native?.modelStyle(pick.bodyId)?.locked)return;
    const overlay=localSelectionOverlay(row.cache,pick,this.#componentHoverFace,this.#componentHoverWire);
    if(overlay){
      if(!this.#componentHoverRoot.parent)this.group.add(this.#componentHoverRoot);
      overlay.name="exact-command-component-hover";overlay.matrixAutoUpdate=false;overlay.matrix.copy(row.root.matrix);
      this.#componentHoverRoot.add(overlay);this.#componentHover={pick,overlay};this.onAnalysisPaint?.();
    }
  }

  /** No gesture wiring here. Callers must inhibit picking during transient
   * edits and supply the same flat ordinary occluders as body picking. */
  pickNativeBlockV2(view:KernelReadProjectionV2,readLease:ReadCurveLease,ray:THREE.Raycaster,
      camera:THREE.OrthographicCamera|THREE.PerspectiveCamera,ordinary:readonly THREE.Object3D[],radius:number):ExactNativeBlockHitV2|undefined {
    const current=readLease();
    if(this.#frameV2!==view||view.documentGraph?.status!=="ready"||!view.documentGraph.instances.length||
      current?.documentId!==view.documentId||current.revision!==view.revision||this.#wire.clippingPlanes?.length)return;
    return this.#native?.pickInstance(ray,camera,[...this.#residents.map(row=>row.surface),
      ...this.#curveWires.map(row=>row.wire),...ordinary],radius);
  }

  pickExactCurveV2(view:KernelReadProjectionV2,readLease:ReadCurveLease,ray:THREE.Raycaster,
                  camera:THREE.Camera,ordinary:THREE.Object3D[],allow:boolean,radius:number,
                  aperture?:ExactCurvePickAperture,wholeRoot=false):(PickResult<ExactCurvePickV2>&{point?:ExactCurveHitV2["point"];surfaceTie?:true})|undefined {
    const validAperture=!!aperture&&Number.isFinite(aperture.px)&&aperture.px>0&&Number.isFinite(aperture.paneHeight)&&aperture.paneHeight>0;
    if(!(Number.isFinite(radius)&&radius>0)&&!validAperture)return;
    // Broad phase only. The exact screen-space hit/occlusion and receipt
    // remain below. Perspective aperture grows with the far depth of
    // each node, not the camera target distance or an arbitrary cap.
    this.group.updateWorldMatrix(true,false);
    let wires:readonly THREE.Line[]=this.#curveIndexWires;
    if(this.group.matrixWorld.equals(new THREE.Matrix4())){
      const m=camera.matrixWorldInverse.elements;
      const radiusForBounds=(box:THREE.Box3)=>{
        const depth=validAperture&&camera instanceof THREE.PerspectiveCamera
          ? Math.max(camera.near,-m[14]-Math.min(m[2]*box.min.x,m[2]*box.max.x)
            -Math.min(m[6]*box.min.y,m[6]*box.max.y)-Math.min(m[10]*box.min.z,m[10]*box.max.z))
          : 1;
        return perspectiveLineThresholdAtDepth(camera,depth,radius,aperture);
      };
      wires=indexedCurveCandidates(wires,ray,radiusForBounds);
    }
    const candidates=wires.filter(objectVisible).map(wire=>this.#curveByWire.get(wire)!);
    if(!candidates.length)return;
    const planes=wholeRoot?this.#wire.clippingPlanes??[]:[];
    const worldVisible=(p:THREE.Vector3)=>planes.every(pl=>pl.distanceToPoint(p)>=-1e-9);
    const hits=collectExactCurveHits(candidates,ray,camera,radius,aperture).filter(h=>worldVisible(h.point));
    if(!hits.length)return;
    const occluders=[...this.#residents.map(({surface})=>surface),...(this.#native?.occluders??[]),...ordinary].filter(objectVisible);
    const exactSurfaces=new Set<THREE.Object3D>(this.#residents.filter(row=>row.version===2).map(row=>row.surface));
    const firstBlock=(probe:THREE.Raycaster)=>probe.intersectObjects(occluders,false).find(h=>withinClip(camera,h.point)&&worldVisible(h.point));
    const prior=ray.params.Line.threshold;
    let cursorBlock:THREE.Intersection|undefined;
    try {
      ray.params.Line.threshold=radius;
      cursorBlock=firstBlock(ray);
    } finally {ray.params.Line.threshold=prior;}

    const visibleHits:(typeof hits[number]&{coplanarExactSurface:boolean})[]=[];
    let claimedBlocked=false;
    for(const c of hits){
      const rayEps=Math.max(1e-5,c.distance*1e-6);
      const proj=c.point.clone().project(camera);
      if(![proj.x,proj.y,proj.z].every(n=>Number.isFinite(n)&&Math.abs(n)<=1)||
        !(camera instanceof THREE.PerspectiveCamera||camera instanceof THREE.OrthographicCamera)){
        claimedBlocked=true;continue;
      }
      const actual=new THREE.Raycaster(undefined,undefined,ray.near,ray.far);
      actual.layers.mask=ray.layers.mask;
      actual.setFromCamera(new THREE.Vector2(proj.x,proj.y),camera);
      const actualDepth=actual.ray.origin.distanceTo(c.point);
      const actualEps=Math.max(1e-5,actualDepth*1e-6);
      actual.params.Line.threshold=perspectiveLineThresholdAtDepth(camera,actualDepth,radius,aperture);
      const cover=firstBlock(actual);
      if(cover){
        if(exactSurfaces.has(cover.object)){
          if(cover.distance<actualDepth-actualEps)continue;
        } else {
          if(cover.distance<actualDepth-actualEps){
            if(cursorBlock&&!exactSurfaces.has(cursorBlock.object)&&cursorBlock.distance<c.distance-rayEps)continue;
            claimedBlocked=true;continue;
          }
          if(cover.distance<=actualDepth+actualEps){
            claimedBlocked=true;continue;
          }
        }
      }
      if(cursorBlock){
        if(!exactSurfaces.has(cursorBlock.object)){
          if(cursorBlock.distance<c.distance-rayEps)continue;
          if(cursorBlock.distance<=c.distance+rayEps){claimedBlocked=true;continue;}
        } else if(cursorBlock.distance<c.distance-rayEps){
          const coplanarBacking=!!cover&&cover.object===cursorBlock.object&&Math.abs(cover.distance-actualDepth)<=actualEps;
          if(!coplanarBacking)continue;
        }
      }
      const coplanarExactSurface=
        (!!cover&&exactSurfaces.has(cover.object)&&Math.abs(cover.distance-actualDepth)<=actualEps)||
        (!!cursorBlock&&exactSurfaces.has(cursorBlock.object)&&Math.abs(cursorBlock.distance-c.distance)<=rayEps);
      visibleHits.push({...c,coplanarExactSurface});
    }
    if(!visibleHits.length)return claimedBlocked?claim:undefined;

    const TIE_OFFSET_RATIO=0.15;
    visibleHits.sort((a,b)=>{
      if(Math.abs(a.offsetRatio-b.offsetRatio)>TIE_OFFSET_RATIO)return a.offsetRatio-b.offsetRatio;
      const depthEps=Math.max(1e-5,Math.min(a.distance,b.distance)*1e-6);
      if(Math.abs(a.distance-b.distance)>depthEps)return a.distance-b.distance;
      if(Math.abs(a.offsetRatio-b.offsetRatio)>1e-6)return a.offsetRatio-b.offsetRatio;
      const idA=a.resident.cache.entityId,idB=b.resident.cache.entityId;
      return idA<idB?-1:idA>idB?1:0;
    });
    const best=visibleHits[0]!;
    const eps=Math.max(1e-5,best.distance*1e-6);
    if(visibleHits.slice(1).some(other=>{
      if(Math.abs(other.offsetRatio-best.offsetRatio)>TIE_OFFSET_RATIO)return false;
      if(Math.abs(other.distance-best.distance)>eps)return false;
      return best.tangent.lengthSq()>0&&other.tangent.lengthSq()>0&&Math.abs(best.tangent.dot(other.tangent))>0.99;
    }))return claim;
    if(!allow||!wholeRoot&&this.#wire.clippingPlanes?.length||!this.#currentCurveView(view,readLease))return claim;
    const resident=best.resident;
    if(resident.locked||!view.curveCaches?.includes(resident.cache)||!this.#currentCurveView(view,readLease))return claim;
    const {x,y,z}=best.point;
    return {claimed:true,pick:this.#curveReceipt(view,resident,wholeRoot),point:Object.freeze({x,y,z}),
      ...(best.coplanarExactSurface?{surfaceTie:true as const}:{})};
  }

  #curveReceipt(view:KernelReadProjectionV2,resident:CurveResident,wholeRoot=false):ExactCurvePickV2 {
    const pick=Object.freeze({kind:"curve" as const,entityId:resident.cache.entityId,documentId:view.documentId,revision:view.revision});
    this.#curvePickProofs.set(pick,{view,resident,clipEpoch:this.#curveClipEpoch,wholeRoot});
    return pick;
  }

  ownsExactCurvePickV2(view:KernelReadProjectionV2,readLease:ReadCurveLease,pick:unknown):pick is ExactCurvePickV2 {
    if(!pick||typeof pick!=="object"||!this.#currentCurveView(view,readLease))return false;
    const proof=this.#curvePickProofs.get(pick as ExactCurvePickV2),clipped=!!this.#wire.clippingPlanes?.length;
    return !!proof&&proof.view===view&&proof.clipEpoch===this.#curveClipEpoch&&
      this.#curveById.get(proof.resident.cache.entityId)===proof.resident&&objectVisible(proof.resident.wire)&&
      (!clipped||proof.wholeRoot&&this.#rootCurveVisible(proof.resident));
  }

  setExactCurveHighlightV2(view?:KernelReadProjectionV2,readLease?:ReadCurveLease,pick?:unknown,extraCurves:readonly ExactCurvePickV2[]=[]) {
    const selected=new Set<CurveResident>();
    if(view&&readLease) for(const candidate of [pick,...extraCurves]) {
      if(this.ownsExactCurvePickV2(view,readLease,candidate)) selected.add(this.#curvePickProofs.get(candidate)!.resident);
    }
    for(const resident of this.#highlightedCurves)if(!selected.has(resident)&&!this.#trimMaskedCurves.has(resident))resident.wire.material=resident.resting;
    for(const resident of selected)if(!this.#highlightedCurves.has(resident)&&!this.#trimMaskedCurves.has(resident))resident.wire.material=this.#selectedCurveWire;
    if(selected.size!==this.#highlightedCurves.size||[...selected].some(row=>!this.#highlightedCurves.has(row)))this.#curveBatch.invalidate();
    this.#highlightedCurves=selected;
  }

  #currentCurveView(view:KernelReadProjectionV2,readLease:ReadCurveLease) {
    const current=readLease();
    return this.#frameV2===view&&current?.documentId===view.documentId&&current.revision===view.revision;
  }

  setExactSelectionV2(view:KernelReadProjectionV2|undefined,pick?:KernelDisplayPickV2,group?:ExactMarqueeSelectionV2,
      intent:"body"|"subObject"="body",subObjects:readonly KernelDisplayPickV2[]=[],
      drawingOccurrences?:readonly string[]) {
    this.#retireUnionMask?.();
    for(const overlay of this.#localOverlays){
      overlay.removeFromParent();
      for(const child of overlay.children)(child as THREE.Mesh).geometry.dispose();
    }
    if(this.#localOverlays.length||this.#exactSelectionResting.size||pick||group?.bodies.length||subObjects.length)
      this.#bodyBatch.invalidate();
    this.#localOverlays=[];
    this.#lodProtectedSources.clear();
    this.#wholeSelectionNavigationEditable=true;
    this.#selectedSubdCageSources.clear();
    for (const [resident,resting] of this.#exactSelectionResting) {
      resident.surface.material=resting.surface; resident.wire.material=resting.wire;
    }
    this.#exactSelectionResting.clear();
    if (!view || this.#frameV2!==view){
      this.#native?.setSelectedInstances(new Set());
      return;
    }
    const instSet=new Set([...(group?.drawingOccurrences??[]),...(drawingOccurrences??[])]);
    this.#native?.setSelectedInstances(instSet);
    const componentBodies=new Set<string>();
    if(intent==="subObject"){
      const seen=new Set<string>();
      for(const selection of [pick,...subObjects]){
        if(!selection||selection.documentId!==view.documentId||selection.revision!==view.revision)continue;
        const resident=this.#bodyById.get(selection.bodyId),key=JSON.stringify([selection.bodyId,selection.kind,selection.id]);
        if(!resident||!objectVisible(resident.surface)||this.#native?.modelStyle(selection.bodyId)?.locked||seen.has(key))continue;
        seen.add(key);componentBodies.add(selection.bodyId);
        this.#lodProtectedSources.add(resident.surface.uuid);
        const overlay=localSelectionOverlay(resident.cache,selection,this.#localFace,this.#selectedWire,this.#selectedVertex);
        if(overlay){resident.surface.parent!.add(overlay);this.#localOverlays.push(overlay);}
      }
    }
    if(intent==="body"||group?.bodies.length){
      for(const selection of [intent==="body"?pick:undefined,...(group?.bodies??[])]) {
        if (!selection || selection.documentId!==view.documentId || selection.revision!==view.revision||componentBodies.has(selection.bodyId)) continue;
        const resident=this.#bodyById.get(selection.bodyId);
        if (!resident || !objectVisible(resident.surface) || this.#exactSelectionResting.has(resident)) continue;
        this.#lodProtectedSources.add(resident.surface.uuid);
        this.#wholeSelectionNavigationEditable&&=!this.#native?.modelStyle(selection.bodyId)?.locked;
        if(resident.cache.bodyClass==="subd")this.#selectedSubdCageSources.add(resident.surface.uuid);
        const veiled=this.#isolationRestingBodies.get(resident);
        this.#exactSelectionResting.set(resident,veiled?{surface:veiled.surface,wire:veiled.wire}:{surface:resident.surface.material,wire:resident.wire.material});
        resident.surface.material=this.#selectedSurface; resident.wire.material=this.#selectedWire;
      }
    }
    if(this.#isolationScope)this.setEditIsolationV2(view,this.#isolationScope);
  }

  /** SketchUp-style group/block edit visual isolation: keep active members crisp
   * and fade all external bodies, curves, points, and block instances behind a
   * pale cool-gray translucent veil, plus a subtle dashed context bounding box. */
  setEditIsolationV2(view:KernelReadProjectionV2|undefined,scope?:{entityIds:ReadonlySet<string>;instanceIds:ReadonlySet<string>}) {
    if(this.#isolationBox){
      this.#isolationBox.removeFromParent();
      this.#isolationBox.geometry.dispose();
      (this.#isolationBox.material as THREE.Material).dispose();
      this.#isolationBox=undefined;
    }
    for(const [row,saved] of this.#isolationRestingBodies){
      if(!this.#exactSelectionResting.has(row)){
        row.surface.material=saved.surface;
        row.wire.material=saved.wire;
      }
      for(const m of saved.clones)m.dispose();
    }
    this.#isolationRestingBodies.clear();
    for(const [row,saved] of this.#isolationRestingCurves){
      if(!this.#highlightedCurves.has(row)&&!this.#trimMaskedCurves.has(row)){
        row.wire.material=saved.material;
      }
      for(const m of saved.clones)m.dispose();
    }
    this.#isolationRestingCurves.clear();
    if(this.#isolationScope||scope)this.#bodyBatch.invalidate();
    this.#isolationScope=scope;
    if(!view||this.#frameV2!==view||!scope){
      this.pointDisplay.setIsolation(undefined);
      this.#native?.setIsolation(undefined);
      return;
    }
    const veilMaterial=(source:THREE.Material|THREE.Material[],isEdge:boolean)=>{
      const clones=(Array.isArray(source)?source:[source]).map(m=>{
        const copy=m.clone();
        copy.clippingPlanes=m.clippingPlanes;
        applyEditVeilToMaterial(copy,isEdge);
        return copy;
      });
      return {replacement:Array.isArray(source)?clones:clones[0],clones};
    };
    const bounds=new THREE.Box3();
    for(const [id,row] of this.#bodyById){
      if(scope.entityIds.has(id)){
        const b=this.selectedBodyBoundsV2(view,id);
        if(b)bounds.union(b);
        continue;
      }
      if(this.#exactSelectionResting.has(row))continue;
      const surface=row.surface.material,wire=row.wire.material;
      const sVeil=veilMaterial(surface,false),wVeil=veilMaterial(wire,true);
      row.surface.material=sVeil.replacement;
      row.wire.material=wVeil.replacement;
      this.#isolationRestingBodies.set(row,{surface,wire,clones:[...sVeil.clones,...wVeil.clones]});
    }
    for(const [id,row] of this.#curveById){
      if(scope.entityIds.has(id)){
        row.wire.updateWorldMatrix(true,false);
        if(!row.wire.geometry.boundingBox)row.wire.geometry.computeBoundingBox();
        if(row.wire.geometry.boundingBox)bounds.union(row.wire.geometry.boundingBox.clone().applyMatrix4(row.wire.matrixWorld));
        continue;
      }
      if(this.#highlightedCurves.has(row)||this.#trimMaskedCurves.has(row))continue;
      const material=row.wire.material;
      const cVeil=veilMaterial(material,true);
      row.wire.material=cVeil.replacement;
      this.#isolationRestingCurves.set(row,{material,clones:cVeil.clones});
    }
    for(const id of scope.entityIds){
      const pt=this.pointDisplay.object(id);
      if(pt)bounds.expandByPoint(pt.getWorldPosition(new THREE.Vector3()));
    }
    for(const id of scope.instanceIds){
      const ib=this.#native?.instanceBounds(id);
      if(ib)bounds.union(ib);
    }
    this.pointDisplay.setIsolation(scope.entityIds);
    this.#native?.setIsolation(scope.instanceIds);
    if(!bounds.isEmpty()){
      const box=buildEditContextBox(bounds);
      this.group.add(box);
      this.#isolationBox=box;
    }
  }

  computeExactSubMarquee(binding:KernelViewportV2Binding,area:MarqueeState,camera:THREE.Camera,pane:PaneRect,allow:(id:string)=>boolean){
    if(this.#frameV2!==binding.view||binding.view.documentGraph?.status==="unavailable"||this.#wire.clippingPlanes?.length)return [];
    const scope=binding.groupEdit?.current(binding.view);
    return collectExactSubMarquee(binding,this.#bodyById.values(),area,camera,pane,id=>
      allow(id)&&!this.#native?.modelStyle(id)?.locked&&(!scope||exactGroupEntityIdsV2(binding.view,[id],scope).length>0),
      objectVisible);
  }

  renderSurface(id:string){return this.#bodyById.get(id)?.surface;}
  isExactVisibleV2(view:KernelReadProjectionV2,id:string) {
    if(this.#frameV2!==view)return false;
    const object=this.#bodyById.get(id)?.surface??this.#curveById.get(id)?.wire??this.pointDisplay.object(id);
    return object?objectVisible(object):!!this.#native?.instanceVisible(id);
  }

  #measureBody(id:string,surface:THREE.Mesh) {
    const basis=new THREE.Matrix3().setFromMatrix4(surface.matrixWorld);
    const offsets=new THREE.Box3(),local=surface.geometry.boundingBox?null:new THREE.Box3();
    const geometry=surface.geometry,attribute=geometry.getAttribute("position"),point=new THREE.Vector3();
    // Authored indices need not reference every buffer vertex. Unreferenced
    // points must not shift the drag pivot or widen the marquee broad phase.
    const index=geometry.index,seen=index?new Uint8Array(attribute.count):null;
    for(let i=0,count=index?.count??attribute.count;i<count;i++){
      const vertex=index?index.getX(i):i;
      if(seen){if(seen[vertex])continue;seen[vertex]=1;}
      point.fromBufferAttribute(attribute,vertex);
      local?.expandByPoint(point); offsets.expandByPoint(point.applyMatrix3(basis));
    }
    if(local)geometry.boundingBox=local;
    const measured={basis,offsets};
    this.#bodyBounds.set(id,measured);
    return measured;
  }

  /** Keep shape extrema separate from world translation (survey coordinates).
   * Normal selection, drag start, and parent translations never walk vertices.
   * A changed ancestor rotation/scale requires one new set of tight extrema. */
  selectedBodyBoundsV2(view:KernelReadProjectionV2|undefined,bodyId:string):THREE.Box3|null {
    if(!view||this.#frameV2!==view||!this.isExactVisibleV2(view,bodyId))return null;
    const surface=this.#bodyById.get(bodyId)?.surface;
    if(!surface)return null;
    surface.updateWorldMatrix(true,false);
    let cached=this.#bodyBounds.get(bodyId);
    if(!cached||!cached.basis.equals(new THREE.Matrix3().setFromMatrix4(surface.matrixWorld))){
      cached=this.#measureBody(bodyId,surface);
    }
    return cached.offsets.isEmpty()?null:
      cached.offsets.clone().translate(new THREE.Vector3().setFromMatrixPosition(surface.matrixWorld));
  }

  /** These are read-only presentation objects for a current whole-object
   * gesture. Returning nothing for any stale/blocked member avoids secretly
   * transforming only part of a mixed selection. */
  exactGumballTargetsV2(view:KernelReadProjectionV2,selection:ExactBatchSelectionV2,
      allowBody=(id:string)=>!!id,allowCurve=(id:string)=>!!id) {
    if(view!==this.#frameV2)return;
    const box=new THREE.Box3(),bodies:{id:string;object:THREE.Object3D}[]=[],curves:typeof bodies=[];
    for(const row of selection.bodies){
      const id=row.bodyId,resident=this.#bodyById.get(id);
      if(!resident||resident.cache!==row||!allowBody(id)||this.#native?.modelStyle(id)?.locked)return;
      const bounds=this.selectedBodyBoundsV2(view,id);
      if(!bounds)return;
      box.union(bounds);bodies.push({id,object:resident.root});
    }
    for(const row of selection.curves){
      const id=row.entityId,resident=this.#curveById.get(id);
      if(!resident||resident.cache!==row||!allowCurve(id)||resident.locked||!objectVisible(resident.wire))return;
      const line=resident.wire;
      line.updateWorldMatrix(true,false);
      if(!line.geometry.boundingBox)line.geometry.computeBoundingBox();
      const bounds=line.geometry.boundingBox;
      if(!bounds||bounds.isEmpty())return;
      box.union(bounds.clone().applyMatrix4(line.matrixWorld));curves.push({id,object:line});
    }
    for(const row of selection.points??[]){
      const id=row.entityId,object=this.pointDisplay.object(id);
      if(!object||this.pointDisplay.cache(id)!==row||!allowCurve(id)||!this.pointDisplay.editable(id))return;
      box.expandByPoint(object.getWorldPosition(new THREE.Vector3()));
      // Like a wire, a displayed point uses its object matrix during a Gumball drag.
      curves.push({id,object});
    }
    for(const id of selection.instances??[]){
      const object=this.#native?.instanceGroup(id),bounds=this.#native?.instanceBounds(id);
      if(!object||!bounds||!objectVisible(object))return;
      box.union(bounds);
      bodies.push({id,object});
    }
    if(!box.isEmpty())return {box,bodies,curves};
  }

  /** A detached preview masks drawing, not the user's right to deselect
   * the committed source. Do not apply this exception to normal or subobject
   * picks, and never infer mask status from a hidden flag alone. */
  #canSubtractMasked(surface:THREE.Object3D){
    return this.#activeMasks.has(surface)&&!!surface.parent&&visible(surface.parent)&&materialVisible(surface);
  }

  /** Continue a successful local edit using its confirmed native IDs in the
   * new resident frame. The host owns the transaction/selection generation;
   * this is not a pointer hit, and never reuses an old selection proof. */
  rebindEditedSelectionV2(binding:KernelViewportV2Binding,retention:{
      target:KernelReadLeaseV2; roots:{bodies:readonly string[];curves:readonly string[];points:readonly string[];instances?:readonly string[]};
      subObjects:readonly Pick<KernelDisplayPickV2,"bodyId"|"kind"|"id">[];
    }, allowBody:(id:string)=>boolean,allowCurve:(id:string)=>boolean,allowPoint=allowCurve) {
    const {view}=binding,read=binding.curve?.readLease,{target,roots,subObjects}=retention;
    const current=()=>!!read&&this.#currentCurveView(view,read)&&
      target.documentId===view.documentId&&target.revision===view.revision;
    if(!read||!current()||binding.orderedPicking||view.documentGraph?.status==="unavailable")return;
    const graph=view.documentGraph,definitions=new Set(graph?.status==="ready"?
      graph.objects.filter(row=>row.owner.kind!=="model").map(row=>row.entityId):[]);
    const allowed=(id:string,permit:(id:string)=>boolean)=>{
      const style=this.#native?.modelStyle(id);
      return current()&&permit(id)&&!definitions.has(id)&&!style?.hidden&&!style?.locked;
    };
    const bodyCaches=new Map(view.caches.map(c=>[c.bodyId,c]));
    const curveCaches=new Map(view.curveCaches?.map(c=>[c.entityId,c]));
    const pointCaches=new Map(view.pointCaches?.map(c=>[c.entityId,c]));
    const bodyPicks:KernelDisplayPickV2[]=[],curvePicks:ExactCurvePickV2[]=[],pointPicks:ExactPointPickV2[]=[],componentPicks:KernelDisplayPickV2[]=[];
    const seen=new Set<string>();
    const unique=(id:string)=>{if(seen.has(id))return false;seen.add(id);return true;};
    // Validate current residents before minting each selection. Any invalid
    // member loses the result as a whole, rather than selecting a subset.
    for(const id of roots.bodies){
      const row=this.#bodyById.get(id),cache=bodyCaches.get(id);
      const valid=()=>!!row&&row.cache===cache&&this.#bodyById.get(id)===row&&allowed(id,allowBody)&&objectVisible(row.surface);
      if(!row||!valid()||!unique(id))return;
      const pick=binding.resolveBody(row.cache,valid);
      if(!pick)return;bodyPicks.push(pick);
    }
    for(const id of roots.curves){
      const row=this.#curveById.get(id),cache=curveCaches.get(id);
      if(!row||row.cache!==cache||!allowed(id,allowCurve)||row.locked||!objectVisible(row.wire)||!unique(id))return;
      const pick=this.#curveReceipt(view,row);
      if(!binding.mintCurveAuthority(pick,()=>allowed(id,allowCurve)&&!row.locked&&this.ownsExactCurvePickV2(view,read,pick)))return;
      curvePicks.push(pick);
    }
    for(const id of roots.points){
      const cache=pointCaches.get(id);
      if(!cache||this.pointDisplay.cache(id)!==cache||!allowed(id,allowPoint)||!this.pointDisplay.editable(id)||!unique(id))return;
      const pick=this.pointDisplay.receipt(id,view,read);
      if(!pick||!binding.mintPointAuthority(pick,()=>allowed(id,allowPoint)&&this.pointDisplay.owns(pick,view,read)))return;
      pointPicks.push(pick);
    }
    // A component continuation uses its exact current body-qualified ID as
    // remapped by Rust, not the stale tessellation ordinal or nearest hit.
    if(subObjects.length&&(bodyPicks.length||curvePicks.length||pointPicks.length))return;
    for(const {bodyId,kind,id} of subObjects){
      const row=this.#bodyById.get(bodyId),cache=bodyCaches.get(bodyId);
      if(!row||row.cache!==cache||!allowed(bodyId,allowBody)||!objectVisible(row.surface)||
         !unique(JSON.stringify([bodyId,kind,id])))return;
      const index=kind==="vertex"?(row.cache.topologyVertices?.findIndex(v=>v.id===id)??-1):(kind==="face"?row.cache.triangleFaceIds:row.cache.edgeSegmentIds).indexOf(id);
      if(index<0)return;
      const pick=binding.resolve(row.cache,kind,index);
      if(!pick||pick.bodyId!==bodyId||pick.kind!==kind||pick.id!==id||binding.ownsBody(pick))return;
      componentPicks.push(pick);
    }
    const instanceIds=new Set(graph?.status==="ready"?graph.instances.filter(i=>i.owner.kind==="model"&&i.mode==="normal").map(i=>i.id):[]);
    const drawingOccurrences=roots.instances??[];
    if(new Set(drawingOccurrences).size!==drawingOccurrences.length||drawingOccurrences.some(id=>!instanceIds.has(id)||!this.#native?.instanceVisible(id)))return;
    return {bodies:bodyPicks,curves:curvePicks,points:pointPicks,subObjects:componentPicks,
      ...(drawingOccurrences.length?{drawingOccurrences}:{})};
  }

  #rootBodyVisible(resident:BodyResident):boolean{
    const planes=this.#wire.clippingPlanes??[];
    if(!planes.length)return true;
    const {surface,wire}=resident;
    surface.updateWorldMatrix(true,false);wire.updateWorldMatrix(true,false);
    return visibleNativeClipPrimitiveV2(surface.geometry,surface.matrixWorld,planes,"triangle")||
      objectVisible(wire)&&visibleNativeClipPrimitiveV2(wire.geometry,wire.matrixWorld,planes,"segment");
  }
  #rootCurveVisible(resident:CurveResident):boolean{
    const planes=this.#wire.clippingPlanes??[];
    if(!planes.length)return true;
    const {wire}=resident;wire.updateWorldMatrix(true,false);
    return visibleNativeClipPrimitiveV2(wire.geometry,wire.matrixWorld,planes,"chain");
  }

  /** Command selection is a whole-object operation across the current
   * renderer, not a simulated ray. Organization-aware callers explicitly
   * request root/occurrence receipts and complete group expansion, while
   * legacy layer-scoped callers retain their separate policy. */
  selectLooseRootsV2(binding:KernelViewportV2Binding,filter:ExactRootSelectionFilterV2,
      allowBody:(id:string)=>boolean,allowCurve:(id:string)=>boolean,allowPoint=allowCurve,onlyIds?:ReadonlySet<string>,purpose?:ExactRootSelectionPurposeV2):ExactRootSelectionResultV2 {
    const {view}=binding, graph=view.documentGraph, read=binding.curve?.readLease;
    const epoch=this.#commandSelectionEpoch,scope=binding.groupEdit?.current(view);
    const refused=(reason:string):ExactRootSelectionResultV2=>({kind:"refused",reason});
    const current=()=>!!read&&this.#currentCurveView(view,read)&&this.#commandSelectionEpoch===epoch&&binding.groupEdit?.current(view)===scope&&
      !!this.group.parent&&objectVisible(this.group)&&(!!purpose||!this.#wire.clippingPlanes?.length)&&
      sameNativeClipPlanesV2(this.#clipProofPlanes,this.#wire.clippingPlanes??[])&&!this.#activeMasks.size;
    if(!current()||!read||binding.orderedPicking)return refused("Current unmasked exact renderer is unavailable.");
    if(graph?.status==="unavailable")return refused("Native document organization is unavailable.");
    if(!purpose&&((!onlyIds&&graph?.status==="ready"&&(graph.groups.length||graph.instances.some(row=>row.owner.kind==="model")))||
      scope))return refused("Selection of Groups and Block occurrences is not supported by this command.");
    const definitions=new Set(graph?.status==="ready"?graph.objects.filter(r=>r.owner.kind!=="model").map(r=>r.entityId):[]);
    const rootInstances=new Set(graph?.status==="ready"?graph.instances.filter(i=>i.owner.kind==="model"&&i.mode==="normal").map(i=>i.id):[]);
    const scopeMembers=purpose&&scope&&graph?.status==="ready"?new Set(exactGroupEntityIdsV2(view,
      [...graph.objects.filter(o=>o.owner.kind==="model").map(o=>o.entityId),...rootInstances],scope)):undefined;
    const wanted=(kind:"body"|"curve"|"point"|"instance")=>filter==="all"||filter===kind;
    const baseEligible=(id:string,allow:(id:string)=>boolean)=>{
      const style=this.#native?.modelStyle(id);
      return (!scopeMembers||scopeMembers.has(id))&&!definitions.has(id)&&allow(id)&&!style?.hidden&&!style?.locked;
    };
    const eligible=(id:string,allow:(id:string)=>boolean,kind:"body"|"curve"|"point"|"instance",seed=true)=>
      (!seed||!onlyIds||onlyIds.has(id))&&baseEligible(id,allow)&&wanted(kind)&&(purpose?.matches?.(id,kind)??true);
    if(view.unavailable.some(r=>wanted(r.kind)&&(!onlyIds||onlyIds.has(r.entityId))&&
        baseEligible(r.entityId,r.kind==="body"?allowBody:allowCurve)))
      return refused("Exact display geometry is incomplete; no partial selection was applied.");
    const bodies:KernelDisplayPickV2[]=[], curves:ExactCurvePickV2[]=[], points:ExactPointPickV2[]=[];
    if(wanted("body")){
      if(view.caches.some(cache=>eligible(cache.bodyId,allowBody,"body")&&this.#bodyById.get(cache.bodyId)?.cache!==cache))
        return refused("An eligible body has no current renderer resident.");
      for(const [id,resident] of this.#bodyById){
        const {cache}=resident;
        if(!eligible(id,allowBody,"body")||!objectVisible(resident.surface)||!this.#rootBodyVisible(resident))continue;
        const valid=()=>current()&&eligible(id,allowBody,"body")&&this.#bodyById.get(id)===resident&&resident.cache===cache&&
          objectVisible(resident.surface)&&this.#rootBodyVisible(resident);
        const pick=binding.resolveBody(cache,valid);
        if(!pick)return refused("An eligible body could not be authenticated.");
        bodies.push(pick);
      }
    }
    if(wanted("curve")){
      if(view.curveCaches?.some(cache=>eligible(cache.entityId,allowCurve,"curve")&&this.#curveById.get(cache.entityId)?.cache!==cache))
        return refused("An eligible curve has no current renderer resident.");
      for(const [id,resident] of this.#curveById){
        if(!eligible(id,allowCurve,"curve")||resident.locked||!objectVisible(resident.wire)||!this.#rootCurveVisible(resident))continue;
        const pick=this.#curveReceipt(view,resident,!!purpose);
        if(!binding.mintCurveAuthority(pick,()=>current()&&eligible(id,allowCurve,"curve")&&!resident.locked&&
          this.ownsExactCurvePickV2(view,read,pick)))return refused("An eligible curve could not be authenticated.");
        curves.push(pick);
      }
    }
    if(wanted("point")){
      for(const cache of view.pointCaches??[]){
        const id=cache.entityId;
        if(!eligible(id,allowPoint,"point"))continue;
        if(this.pointDisplay.cache(id)!==cache)return refused("An eligible point has no current renderer resident.");
        if(!this.pointDisplay.rootEditable(id))continue;
        const pick=this.pointDisplay.rootReceipt(id,view,read);
        if(!pick||!binding.mintPointAuthority(pick,()=>current()&&eligible(id,allowPoint,"point")&&this.pointDisplay.ownsRoot(pick,view,read)))
          return refused("An eligible point could not be authenticated.");
        points.push(pick);
      }
    }
    const drawingOccurrences=purpose&&wanted("instance")?[...rootInstances].filter(id=>eligible(id,allowBody,"instance")&&this.#native?.instanceVisible(id)):[];
    let hits:ExactMarqueeSelectionV2={bodies,curves,...(points.length?{points}:{}),...(drawingOccurrences.length?{drawingOccurrences}:{})};
    let skippedGroupSeeds=0;
    if(purpose){
      const memberBody=(id:string)=>{
        if(rootInstances.has(id))return eligible(id,allowBody,"instance",false)&&!!this.#native?.instanceVisible(id);
        const row=this.#bodyById.get(id);return !!row&&eligible(id,allowBody,"body",false)&&this.#rootBodyVisible(row);
      };
      const memberCurve=(id:string)=>{const row=this.#curveById.get(id);return !!row&&eligible(id,allowCurve,"curve",false)&&this.#rootCurveVisible(row);};
      const memberPoint=(id:string)=>eligible(id,allowPoint,"point",false)&&this.pointDisplay.rootEditable(id);
      const idsOf=(h:ExactMarqueeSelectionV2)=>[...h.bodies.map(p=>p.bodyId),...h.curves.map(p=>p.entityId),...(h.points??[]).map(p=>p.entityId),...(h.drawingOccurrences??[])];
      const rawIds=idsOf(hits);
      hits=this.expandExactGroupSelectionV2(binding,hits,memberBody,memberCurve,memberPoint,false,true);
      const selected=new Set(idsOf(hits));
      skippedGroupSeeds=rawIds.filter(id=>!selected.has(id)).length;
      if(hits.drawingOccurrences?.length){
        const ids=Object.freeze([...hits.drawingOccurrences]);
        hits=Object.freeze({...hits,drawingOccurrences:ids});
        rootOccurrenceProofs.set(hits,{binding,current:()=>current()&&ids.every(id=>rootInstances.has(id)&&memberBody(id)&&this.#native?.instanceVisible(id))});
      }
    }
    return {kind:"ready",hits,...(skippedGroupSeeds?{skippedGroupSeeds}:{})};
  }

  /** Expand authenticated hits, never a user-entered ID. Every member needs
   * a current renderer resident and whole-object proof; never move part of a
   * group when a hidden, locked or unsupported member cannot be picked. */
  expandExactGroupSelectionV2(binding:KernelViewportV2Binding,hits:ExactMarqueeSelectionV2,
      allowBody:(id:string)=>boolean,allowCurve:(id:string)=>boolean,allowPoint=allowCurve,subtract=false,wholeRootCommand=false):ExactMarqueeSelectionV2 {
    const {view}=binding, graph=view.documentGraph;
    if(this.#frameV2!==view)return {bodies:[],curves:[]};
    if(graph?.status!=="ready")return hits;
    const rootInstances=new Set(graph.instances.filter(i=>i.owner.kind==="model"&&i.mode==="normal").map(i=>i.id));
    const eligibleInstance=(id:string)=>rootInstances.has(id)&&allowBody(id)&&!!this.#native?.instanceVisible(id);
    const drawingOccurrences=(hits.drawingOccurrences??[]).filter(eligibleInstance);
    if(!graph.groups.length)return hits.drawingOccurrences?{...hits,drawingOccurrences}:hits;

    const scope=binding.groupEdit?.current(view), lease=binding.curve?.readLease;
    const epoch=this.#commandSelectionEpoch;
    const current=()=>this.#frameV2===view&&this.#commandSelectionEpoch===epoch&&binding.groupEdit?.current(view)===scope;
    const seeds=[...hits.bodies.filter(p=>!!binding.bodyEditSelection(p)).map(p=>p.bodyId),
      ...(hits.points??[]).filter(p=>binding.ownsPoint(p)).map(p=>p.entityId),
      ...hits.curves.filter(p=>binding.ownsCurve(p)).map(p=>p.entityId),
      ...drawingOccurrences];
    const bodies=new Map<string,KernelDisplayPickV2>(),curves=new Map<string,ExactCurvePickV2>();
    const points=new Map<string,ExactPointPickV2>();
    const instances=new Set<string>();
    const receipts=new Map<string,KernelDisplayPickV2|ExactCurvePickV2|ExactPointPickV2|string|undefined>();
    const memberPick=(id:string)=>{
      if(receipts.has(id))return receipts.get(id);
      if(rootInstances.has(id)){
        const value=eligibleInstance(id)?id:undefined;
        receipts.set(id,value);
        return value;
      }
      const body=this.#bodyById.get(id), curve=this.#curveById.get(id);
      let pick:KernelDisplayPickV2|ExactCurvePickV2|ExactPointPickV2|undefined;
      if(body&&allowBody(id)&&(objectVisible(body.surface)||(subtract&&this.#canSubtractMasked(body.surface)))&&
          !this.#native?.modelStyle(id)?.locked){
        pick=binding.resolveBody(body.cache,()=>current()&&this.#bodyById.get(id)===body&&allowBody(id)&&
          (objectVisible(body.surface)||(subtract&&this.#canSubtractMasked(body.surface)))&&!this.#native?.modelStyle(id)?.locked);
      }else if(curve&&lease&&allowCurve(id)&&!curve.locked&&objectVisible(curve.wire)&&
        (wholeRootCommand||!this.#wire.clippingPlanes?.length)&&this.#currentCurveView(view,lease)){
        const receipt=this.#curveReceipt(view,curve,wholeRootCommand);
        if(binding.mintCurveAuthority(receipt,()=>current()&&allowCurve(id)&&this.ownsExactCurvePickV2(view,lease,receipt)))pick=receipt;
      }
      if(!body&&!curve&&lease&&allowPoint(id)){
        const point=wholeRootCommand?this.pointDisplay.rootReceipt(id,view,lease):this.pointDisplay.receipt(id,view,lease);
        if(point&&binding.mintPointAuthority(point,()=>current()&&allowPoint(id)&&
          (wholeRootCommand?this.pointDisplay.ownsRoot(point,view,lease):this.pointDisplay.owns(point,view,lease))))pick=point;
      }
      receipts.set(id,pick);
      return pick;
    };
    for(const members of exactGroupPickSetsV2(view,seeds,scope)){
      const picks=members.map(memberPick);
      if(picks.some(p=>!p))continue;
      for(const pick of picks){
        if(typeof pick==="string")instances.add(pick);
        else if(pick?.kind==="curve")curves.set(pick.entityId,pick);
        else if(pick?.kind==="point")points.set(pick.entityId,pick);
        else if(pick)bodies.set(pick.bodyId,pick);
      }
    }
    return {bodies:[...bodies.values()],curves:[...curves.values()],...(points.size?{points:[...points.values()]}:{}),...(instances.size?{drawingOccurrences:[...instances]}:{})};
  }

  /** Both paths use a cropped six-plane camera frustum, not a projected
   * 2D bounding box. Near/far planes reject behind-camera vertices while
   * crossing can still intersect a face even when every corner is outside. */
  computeExactMarqueeSelection(binding:KernelViewportV2Binding,area:MarqueeState,camera:THREE.Camera,pane:PaneRect,
      allowBody:(id:string)=>boolean,allowCurve:(id:string)=>boolean,allowPoint=allowCurve,subtract=false) {
    const bodies:KernelDisplayPickV2[]=[],curves:ExactCurvePickV2[]=[];
    const {view}=binding;
    if(this.#frameV2!==view||view.documentGraph?.status==="unavailable"||this.#wire.clippingPlanes?.length)return {bodies,curves};
    // A drag crossing a quad-pane seam belongs to its original camera only.
    const clamp=(v:number,lo:number,hi:number)=>Math.max(lo,Math.min(hi,v));
    const m={startX:clamp(area.startX,pane.left,pane.left+pane.width),curX:clamp(area.curX,pane.left,pane.left+pane.width),
      startY:clamp(area.startY,pane.top,pane.top+pane.height),curY:clamp(area.curY,pane.top,pane.top+pane.height)};
    camera.updateWorldMatrix(true,false);
    const test=meshMarqueeTest(camera,pane,marqueeRectFromState(m));
    for(const [id,{surface,cache}] of this.#bodyById){
      const masked=subtract&&this.#canSubtractMasked(surface);
      if(!allowBody(id)||(!masked&&!objectVisible(surface))||this.#native?.modelStyle(id)?.locked)continue;
      if(!surface.geometry.boundingBox)surface.geometry.computeBoundingBox();
      if(!test({id,object:surface,box:surface.geometry.boundingBox!},masked))continue;
      // This is a body hit, not a specific face. Only the issuing binding can
      // later authenticate this receipt for a body edit on the current lease.
      const body=binding.resolveBody(cache);
      if(body)bodies.push(body);
    }
    const lease=binding.curve?.readLease;
    if(lease&&this.#currentCurveView(view,lease)){
      const records=this.#curveWires.filter(r=>!r.locked&&objectVisible(r.wire)&&allowCurve(r.cache.entityId))
        .map(r=>({id:r.cache.entityId,object:r.wire,points:r.cache.positions}));
      for(const id of computeMarqueeCurveSelection(records,m,camera,pane,new Set())){
        const pick=this.#curveReceipt(view,this.#curveById.get(id)!);
        if(binding.mintCurveAuthority(pick,()=>this.ownsExactCurvePickV2(view,lease,pick)))curves.push(pick);
      }
    }
    const points=lease?this.pointDisplay.marquee(view,lease,m,camera,pane)
      .filter(p=>allowPoint(p.entityId)&&binding.mintPointAuthority(p,()=>this.pointDisplay.owns(p,view,lease))):[];
    const drawingOccurrences=this.#native?.drawingMarquee(m,camera,pane)??[];
    // Actual occurrence hits are seeds of the very same complete-group
    // resolver as body/curve/point hits. Never add occurrence IDs back after a
    // group's members have failed the all-or-none renderer eligibility check.
    return this.expandExactGroupSelectionV2(binding,{bodies,curves,...(points.length?{points}:{}),
      ...(drawingOccurrences.length?{drawingOccurrences}:{})},allowBody,allowCurve,allowPoint,subtract);
  }

  maskV2(view:KernelReadProjectionV2,bodyId:string) {
    if(this.#frameV2!==view||this.#retireUnionMask)return;
    const row=this.#bodyById.get(bodyId);
    if(!row||!objectVisible(row.surface))return;
    const {surface,wire}=row, surfaceVisible=surface.visible, wireVisible=wire.visible;
    const restore=()=>{
      if(this.#activeMasks.get(surface)!==restore)return;
      this.#activeMasks.delete(surface);
      surface.visible=surfaceVisible;wire.visible=wireVisible;
    };
    return {
      hide:()=>{
        if(this.#frameV2!==view||this.#retireUnionMask||this.#activeMasks.has(surface)||!objectVisible(surface))return;
        this.#commandSelectionEpoch++;
        this.#activeMasks.set(surface,restore);
        surface.visible=false;wire.visible=false;
      },
      restore,
      current:()=>this.#frameV2===view&&this.#bodyById.get(bodyId)===row&&
        this.#activeMasks.get(surface)===restore&&!surface.visible&&!wire.visible&&
        !!surface.parent&&visible(surface.parent),
    };
  }

  /** The retained cutting roots remain visible and pick-identical, but a
   * preview of the enclosed Split piece must not be occluded by their depth
   * buffer. Clone material(s), never the resident geometry or shared style. */
  #translucentBooleanContextV2(view:KernelReadProjectionV2,id:string,row:BodyResident){
    const entry=(object:THREE.Mesh|THREE.LineSegments,opacity:number)=>{
      const original=object.material,order=object.renderOrder;
      const clones=(Array.isArray(original)?original:[original]).map(m=>{
        const copy=m.clone();
        copy.opacity=Math.min(opacity,m.opacity);
        copy.transparent=true;copy.depthWrite=false;
        copy.clippingPlanes=m.clippingPlanes;
        return copy;
      });
      const replacement=Array.isArray(original)?clones:clones[0];
      const contextOrder=Math.min(order,-1);
      object.material=replacement;object.renderOrder=contextOrder;
      return {
        current:()=>object.material===replacement&&object.renderOrder===contextOrder&&
          clones.every(m=>m.transparent&&!m.depthWrite),
        restore(){
          if(object.material===replacement)object.material=original;
          if(object.renderOrder===contextOrder)object.renderOrder=order;
          for(const clone of clones)clone.dispose();
        },
      };
    };
    const surface=entry(row.surface,.18),wire=entry(row.wire,.65);
    const restoreAnalysis=this.#surfaceAnalysis.suppress(row.surface);
    return {
      current:()=>this.#frameV2===view&&this.#bodyById.get(id)===row&&objectVisible(row.surface)&&surface.current()&&wire.current(),
      restore(){surface.restore();wire.restore();restoreAnalysis();},
    };
  }

  /** All-or-nothing presentation mask. A new projection, selection,
   * display mode or clip state retires the mask. For a native Boolean
   * receipt the targets are the actual changed/consumed whole roots. */
  maskUnionReplacementV2(view:KernelReadProjectionV2,operands:readonly string[],onRetired:()=>void,nativeReceipt=false,retained:readonly string[]=[],edgeFeature=false) {
    const planes=this.#wire.clippingPlanes;
    if(this.#frameV2!==view||view.documentGraph?.status==="unavailable"||
      (!nativeReceipt&&(view.documentGraph||!this.#surface.colorWrite||!this.#surface.depthWrite||planes?.length))||
      !this.group.parent||!objectVisible(this.group)||(!edgeFeature&&this.#localOverlays.length)||this.#activeMasks.size||
      this.#retireUnionMask||operands.length<(nativeReceipt?1:3)||operands.length>(edgeFeature?256:16)||
      [...operands].some(id=>typeof id!=="string"||!id.trim()||this.#native?.modelStyle(id)?.locked)||
      new Set(operands).size!==operands.length||
      (!nativeReceipt&&retained.length>0)||operands.length+retained.length>(edgeFeature?256:16)||
      new Set(retained).size!==retained.length||retained.some(id=>operands.includes(id)))return;
    // Validate every contextual root before changing any resident or mask.
    const contextRows=retained.map(id=>this.#bodyById.get(id));
    if(contextRows.some((row,i)=>!row||!objectVisible(row.surface)||this.#native?.modelStyle(retained[i])?.locked))return;
    const roots=new Set(operands.map(id=>this.#bodyById.get(id)?.surface.parent));
    const local=edgeFeature?this.#localOverlays.map(overlay=>({overlay,visible:overlay.visible,parent:overlay.parent})):[];
    if(local.some(row=>!row.parent||!roots.has(row.parent)))return;
    const masks=operands.map(id=>this.maskV2(view,id));
    if(masks.some(m=>!m))return;
    const valid=masks.flatMap(m=>m?[m]:[]);
    for(const m of valid)m.hide();
    if(!valid.every(m=>m.current())){
      for(const m of valid)m.restore();
      return;
    }
    for(const row of local)row.overlay.visible=false;
    const contexts=contextRows.map((row,i)=>this.#translucentBooleanContextV2(view,retained[i],row!));
    let live=true;
    const restore=()=>{
      if(!live)return;
      live=false;
      if(this.#retireUnionMask===retire)this.#retireUnionMask=undefined;
      for(const context of contexts)context.restore();
      for(const row of local)if(row.overlay.parent===row.parent)row.overlay.visible=row.visible;
      for(const m of valid)m.restore();
    };
    const retire=()=>{restore();onRetired();};
    this.#retireUnionMask=retire;
    const clipping=(planes??[]).map(plane=>plane.clone());
    const clippingCurrent=()=>{
      const current=this.#wire.clippingPlanes??[];
      return current.length===clipping.length&&clipping.every((plane,i)=>plane.equals(current[i]));
    };
    return {maskedIds:Object.freeze([...operands]),planes,current:()=>live&&this.#retireUnionMask===retire&&
      this.#activeMasks.size===valid.length&&valid.every(m=>m.current())&&contexts.every(c=>c.current())&&
      local.every(row=>row.overlay.parent===row.parent&&!row.overlay.visible)&&
      !!this.group.parent&&clippingCurrent()&&objectVisible(this.group),restore};
  }

  #indexedBodies(ray:THREE.Raycaster,radius?:number|((box:THREE.Box3)=>number)){
    this.group.updateWorldMatrix(true,false);
    if(!this.group.matrixWorld.equals(identityPlacement)||this.#bodyById.size<128)return undefined;
    this.#bodyPickIndex??=new ExactCadBodyPickIndex(this.#bodyById);
    return this.#bodyPickIndex.query(ray.ray,radius);
  }

  #surfaceRowsOnRay(ray:THREE.Raycaster):Resident[]{
    const exact=this.#indexedBodies(ray);
    return (exact?[...this.#legacyResidents,...exact]:this.#residents).filter(r=>objectVisible(r.surface));
  }

  #surfacesOnRay(ray:THREE.Raycaster){
    return this.#surfaceRowsOnRay(ray).map(r=>r.surface);
  }

  #hit(ray:THREE.Raycaster,camera:THREE.Camera,ordinary:THREE.Object3D[],
       edgeRadius:number,allow:(resident:Resident)=>boolean,exactEdgeHalo=false,touching?:(object:THREE.Object3D)=>boolean,aperture?:ExactCurvePickAperture) {
    const screenOffset=aperture&&camera instanceof THREE.PerspectiveCamera?(point:THREE.Vector3)=>{
      const z=-point.clone().applyMatrix4(camera.matrixWorldInverse).z;
      const direction=ray.ray.direction.clone().transformDirection(camera.matrixWorldInverse);
      if(direction.z>=0)return Infinity;
      const origin=ray.ray.origin.clone().applyMatrix4(camera.matrixWorldInverse);
      const t=(-z-origin.z)/direction.z;
      const cursor=origin.addScaledVector(direction,t).applyMatrix4(camera.projectionMatrix),q=point.clone().project(camera);
      return Math.hypot((cursor.x-q.x)*camera.aspect,cursor.y-q.y)*aperture.paneHeight/2;
    }:undefined;
    const radiusForBounds=screenOffset?(box:THREE.Box3)=>{
      const m=camera.matrixWorldInverse.elements,depth=Math.max((camera as THREE.PerspectiveCamera).near,-m[14]-Math.min(m[2]*box.min.x,m[2]*box.max.x)
        -Math.min(m[6]*box.min.y,m[6]*box.max.y)-Math.min(m[10]*box.min.z,m[10]*box.max.z));
      return perspectiveLineThresholdAtDepth(camera,depth,edgeRadius,aperture);
    }:undefined;
    const radiusForWire=(wire:THREE.LineSegments)=>{
      if(!radiusForBounds)return edgeRadius;
      if(!wire.geometry.boundingBox)wire.geometry.computeBoundingBox();
      const bounds=wire.geometry.boundingBox?.clone().applyMatrix4(wire.matrixWorld);
      return bounds?radiusForBounds(bounds):edgeRadius;
    };
    const inAperture=(h:THREE.Intersection)=>!screenOffset||screenOffset(h.point)<=aperture!.px;
    if(!this.#residents.length)return;
    const residents=this.#surfaceRowsOnRay(ray),owned=residents.map(r=>r.surface);
    const intersections=ray.intersectObjects(owned,false);
    const hit=intersections.find(h=>withinClip(camera,h.point));
    if(!hit){
      if(!exactEdgeHalo||!Number.isFinite(edgeRadius)||edgeRadius<=0||this.#surface.clippingPlanes?.length)return;
      const nearby=this.#indexedBodies(ray,radiusForBounds??edgeRadius)??this.#bodyById.values(),outside=[...ordinary,...(this.#native?.occluders??[])].filter(objectVisible);
      const cursorCover=ray.intersectObjects(outside,false).find(h=>withinClip(camera,h.point));
      const blockers=(probe:THREE.Raycaster)=>[...this.#surfacesOnRay(probe),...outside],prior=ray.params.Line.threshold;
      const candidates:{resident:Extract<Resident,{version:2}>;kind:"edge";index:number;hit:THREE.Intersection}[]=[];
      ray.params.Line.threshold=edgeRadius;
      try {
        for(const resident of nearby){
          if(!allow(resident)||!objectVisible(resident.surface)||!objectVisible(resident.wire))continue;
          ray.params.Line.threshold=radiusForWire(resident.wire);
          const edges=ray.intersectObject(resident.wire,false).filter(h=>h.index!==undefined&&withinClip(camera,h.point)&&inAperture(h)&&
            (!cursorCover||cursorCover.distance>h.distance+1e-6));
          const index=frontEdgeIndex(resident.cache,resident.wire,edges,ray,camera,blockers,resident.surface,undefined,screenOffset);
          if(index===null)return claim;
          if(index===undefined)continue;
          const edge=edges.find(h=>Math.floor(h.index!/2)===index)!;
          candidates.push({resident,kind:"edge",index,hit:edge});
        }
      } finally {ray.params.Line.threshold=prior;}
      candidates.sort((a,b)=>(screenOffset?screenOffset(a.hit.point)-screenOffset(b.hit.point):ray.ray.distanceSqToPoint(a.hit.point)-ray.ray.distanceSqToPoint(b.hit.point))||a.hit.distance-b.hit.distance);
      const [first,second]=candidates;
      if(first&&second&&first.hit.point.distanceToSquared(second.hit.point)<1e-12)return claim;
      return first;
    }
    const epsilon=Math.max(1e-6,hit.distance*1e-7);
    const obstruction=ray.intersectObjects([...ordinary,...(this.#native?.occluders??[])].filter(objectVisible),false)
      .find(h=>withinClip(camera,h.point)&&h.distance<=hit.distance+epsilon);
    if(obstruction)return obstruction.distance<hit.distance-epsilon?undefined:claim;
    if(this.#surface.clippingPlanes?.length)return claim;
    const item=residents.find(r=>r.surface===hit.object);
    if(!item||!allow(item)||hit.faceIndex==null)return claim;
    // A clipped, coincident or ambiguous front never authorizes an exact ID.
    if(intersections.some(h=>h.object!==hit.object&&withinClip(camera,h.point)&&Math.abs(h.distance-hit.distance)<=epsilon))return claim;
    let kind:"face"|"edge"="face",index=hit.faceIndex,componentHit=hit;
    const rayEdgeThreshold=ray.params.Line.threshold;
    ray.params.Line.threshold=radiusForWire(item.wire);
    try {
      const edges=edgeRadius>0?ray.intersectObject(item.wire,false).filter(h=>
        h.index!==undefined&&withinClip(camera,h.point)&&inAperture(h)&&(aperture||h.point.distanceTo(hit.point)<=edgeRadius*1.75)):[];
      if(edges.length) {
        if(item.version===2){
          const outside=[...ordinary,...(this.#native?.occluders??[])].filter(objectVisible);
          const best=frontEdgeIndex(item.cache,item.wire,edges,ray,camera,
            probe=>[...this.#surfacesOnRay(probe),...outside],item.surface,touching,screenOffset);
          if(best===null)return claim; // distinct authored edges geometrically overlap
          if(best!==undefined){kind="edge";index=best;if(aperture)componentHit=edges.find(h=>Math.floor(h.index!/2)===best)??hit;} // otherwise the visible face wins
        } else {
          if(edges.length>1)return claim;
          kind="edge";index=Math.floor(edges[0]!.index!/2);
        }
      }
    } finally {
      ray.params.Line.threshold=rayEdgeThreshold;
    }
    return {resident:item,kind,index,hit:componentHit};
  }

  raycastSurfacePointV2(ray:THREE.Raycaster,camera:THREE.Camera):{point:[number,number,number];distance:number}|null {
    const surfaces=[...this.#surfacesOnRay(ray),...(this.#native?.occluders??[]).filter(objectVisible)];
    if(!surfaces.length)return null;
    const clips=this.#surface.clippingPlanes??[];
    const hit=ray.intersectObjects(surfaces,false).find(h=>
      withinClip(camera,h.point)&&clips.every(pl=>pl.distanceToPoint(h.point)>=-1e-6));
    return hit?{point:[hit.point.x,hit.point.y,hit.point.z],distance:hit.distance}:null;
  }

  pencilSnaps(view:KernelReadProjectionV2,instance:string){
    if(this.#frameV2===view&&this.#native)return {...view,...this.#native.pencilSnaps(instance)};
  }

  nativeBounds(view:KernelReadProjectionV2):THREE.Box3|null {
    if(this.#frameV2!==view||!this.#native)return null;
    const box=new THREE.Box3().setFromObject(this.#native.root);
    return box.isEmpty()?null:box;
  }

  nativeInstanceBoundsV2(id:string):THREE.Box3|null {
    return this.#native?.instanceBounds(id)??null;
  }

  nativeInstanceQuaternionV2(id:string):THREE.Quaternion|undefined {
    return this.#native?.instanceQuaternion(id);
  }

  renderNativeSurfaces(){
    return this.#native?.renderSurfaces()??{meshes:[],instanced:[]};
  }

  renderNativeSegments(){
    return this.#native?.renderSegments()??[];
  }

  setNativeBatchGhost(view?:KernelReadProjectionV2,ghost?:NativeBatchGhostV2&{trimSources?:readonly string[]}){
    if(this.#nativeGhost||ghost||this.#trimMaskedCurves.size)this.#curveBatch.invalidate();
    this.#nativeGhost?.dispose();this.#nativeGhost=undefined;
    for(const row of this.#trimMaskedCurves)row.wire.material=this.#highlightedCurves.has(row)?this.#selectedCurveWire:row.resting;
    this.#trimMaskedCurves.clear();
    if(!ghost){
      // The presentation effect clears before mounting its successor in the same commit.
      const retired=this.#nativeGhostSurface;
      if(retired)queueMicrotask(()=>{
        if(!this.#nativeGhost&&this.#nativeGhostSurface===retired)this.#disposeNativeGhostSurface();
      });
      return;
    }
    if(!view||this.#frameV2!==view||ghost.lease.documentId!==view.documentId||ghost.lease.revision!==view.revision){
      this.#disposeNativeGhostSurface();return;
    }
    // Only the unstyled, flat, single-body overlay can borrow this owner's material.
    const body=ghost.bodies.length===1&&!ghost.graph&&!ghost.curves.length&&!ghost.points.length&&!ghost.trimSources?.length
      ?ghost.bodies[0]:undefined;
    const surface=this.#nativeGhostSurface;
    if(!body||surface?.view!==view||surface.lease!==ghost.lease||surface.bodyId!==body.bodyId)
      this.#disposeNativeGhostSurface();
    if(body)this.#nativeGhostSurface??={view,lease:ghost.lease,bodyId:body.bodyId,material:createNativeGhostSurfaceV2()};
    this.#nativeGhost=mountNativeBatchGhostV2(this.group,ghost,this.#wire.clippingPlanes,this.#nativeGhostSurface?.material);
    if(!this.#nativeGhost)this.#disposeNativeGhostSurface();
    if(ghost.curves.length&&!this.#nativeGhost)return;
    for(const id of ghost.trimSources??[]){
      const row=this.#curveById.get(id);if(!row)continue;
      row.wire.material=this.#trimMaskMaterial;this.#trimMaskedCurves.add(row);
    }
  }

  setCornerPreview(view?:KernelReadProjectionV2,preview?:import("../app/exactCornerToolV2").ExactCornerPreviewV2) {
    if(this.#cornerWire){
      this.group.remove(this.#cornerWire);
      this.#cornerWire.geometry.dispose();
      this.#cornerWire=undefined;
    }
    if(!view||view!==this.#frameV2||preview?.lease.documentId!==view.documentId||preview.lease.revision!==view.revision)return;
    const cache=preview.cache,geometry=new THREE.BufferGeometry().setAttribute("position",positions(cache.positions));
    const wire=cache.representation==="line"?new THREE.LineSegments(geometry,this.#cornerPreviewWire):
      new THREE.Line(geometry,this.#cornerPreviewWire);
    const {x,y,z}=cache.placement.origin;
    wire.position.set(x,y,z);
    wire.name="exact-corner-preview";
    this.group.add(wire);
    this.#cornerWire=wire; // not in the resident hit or selection sets
  }

  dispose() {
    this.pencilBatch.dispose();
    this.sync(undefined);
    this.#disposeNativeGhostSurface();
    this.#nativeGhostShaderSeed?.surface.dispose();this.#nativeGhostShaderSeed?.wire.dispose();this.#nativeGhostShaderSeed=undefined;
    this.#bodyBatch.dispose();
    this.#curveBatch.dispose();
    this.group.removeFromParent();
    this.pointDisplay.dispose();
    this.#surface.dispose();this.#wire.dispose();this.#curve.dispose();this.#selectedCurveWire.dispose();this.#cornerPreviewWire.dispose();
    this.#componentHoverWire.dispose();this.#componentHoverFace.dispose();this.#selectedSurface.dispose();this.#selectedWire.dispose();this.#selectedVertex.dispose();this.#localFace.dispose();this.#trimMaskMaterial.dispose();
  }
}
