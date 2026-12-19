import {certifyRectangleDividerContact,type RectangleDividerAnchor} from "../core/geometry/rectangleDivider";
import type {SketchRectangleDivider} from "../core/geometry/rectangleDividerDisplay";
import type {Pt} from "../core/geometry/math";
import type {Tomo3DProjectState} from "../core/projectIO";
import {readySketchRectangleProjectCodec} from "./sketchRectangleProjectCodec";
import type {TriMeshData} from "../types/blueprint";
import type {DocumentStore} from "./documentStore";
import {buildSketchRectangleMesh,decodeSketchRectangleOwners,encodeSketchRectangleOwners,sketchRectangleOwnerFormat,
  sketchRectangleRegionAt,type SketchRectangleOwner} from "./sketchRectangleOwners";
import type {DocSnapshot} from "./types";

type Scene=ReturnType<DocumentStore<unknown>["getSnapshot"]>;
type Host<E>=Readonly<{
  store:DocumentStore<E>;
  /** Fresh token for the current actual render view/clip/pointer context.
   * No token when disabled, clipped, busy, or not in the pilot viewport. */
  viewLease():object|undefined;
  editable(source:TriMeshData):boolean;
  allocateId():string;
  project(sceneMeshes:TriMeshData[]):Tomo3DProjectState;
  capture():E;
  publish(patch:Partial<DocSnapshot>,next:Scene):void;
}>;
export type SketchDividerRimPick=Readonly<{edgeId:string;t:number;point:Readonly<Pt>}>;
export type SketchDividerRegionPick=Readonly<{regionId:string;planePoint:Readonly<Pt>;normal:Readonly<Pt>}>;
export type SketchDividerPreview=Readonly<{kind:"split"|"pull";source:TriMeshData;mesh:TriMeshData}>;

function freezeMesh(mesh:TriMeshData) {
  for(const list of [mesh.positions,mesh.normals,mesh.edges]) {
    for(const row of list)Object.freeze(row);
    Object.freeze(list);
  }
  Object.freeze(mesh.indices);Object.freeze(mesh.color);
  return Object.freeze(mesh);
}

/** App-local authority with fresh immutable picks and a single displayed
 * candidate. The viewport must authenticate the actual front MeshRecord
 * before asking to bind a rim/triangle; a coordinate match is not a pick. */
export function createSketchRectangleDividerEditor<E>(host:Host<E>) {
  const {store}=host;
  let epoch={};
  function scope(source:TriMeshData) {
    const scene=store.getSnapshot(),view=host.viewLease();
    if(!view||scene.exactRegistry||scene.cadLineReferences.length||!scene.sceneMeshes.includes(source)||!host.editable(source))return;
    const own=scene.sketchRectangleOwners.find(o=>o.meshId===source.id);
    const ticket=own ? undefined : store.authoredRectangle(source);
    const owner=own ?? ticket?.owner;
    if(!owner)return;
    return {source,owner,ticket,scene,view,epoch,session:store.session,revision:store.revision,marker:store.marker};
  }
  type Scope=NonNullable<ReturnType<typeof scope>>;
  const current=(key:Scope)=>key.epoch===epoch&&key.scene===store.getSnapshot()&&key.view===host.viewLease()&&
    key.session===store.session&&key.revision===store.revision&&key.marker===store.marker&&host.editable(key.source)&&
    (!key.ticket||store.authoredRectangle(key.source)===key.ticket);
  const rims=new WeakMap<SketchDividerRimPick,Scope>();
  const tops=new WeakMap<SketchDividerRegionPick,Scope>();
  let pending:{key:Scope;receipt:SketchDividerPreview;patch:Partial<DocSnapshot>;rendered:boolean}|undefined;

  const authoredRim=(source:TriMeshData)=>scope(source)?.ticket?.owner.outer.boundary;
  function captureRim(source:TriMeshData,hit:RectangleDividerAnchor) {
    const key=scope(source);
    if(!key||key.owner.inset||key.owner.lift||key.owner.divider)return;
    const b=key.owner.outer.boundary,exact=certifyRectangleDividerContact(b.corners,b.edgeIds,hit);
    if(!exact)return;
    const receipt:SketchDividerRimPick=Object.freeze({edgeId:hit.edgeId,t:hit.t,point:Object.freeze(exact.point)});
    rims.set(receipt,key);return receipt;
  }
  function captureRegion(source:TriMeshData,triangle:number) {
    const key=scope(source);
    if(!key?.owner.divider)return;
    const id=sketchRectangleRegionAt(key.owner,source,triangle);
    if(!id||!key.owner.divider.ids.newRegions.includes(id))return;
    const n=source.indices[3*triangle]!;
    const receipt:SketchDividerRegionPick=Object.freeze({regionId:id,planePoint:Object.freeze([...source.positions[n]!] as Pt),
      normal:Object.freeze([...source.normals[n]!] as Pt)});
    tops.set(receipt,key);return receipt;
  }
  function make(key:Scope,divider:SketchRectangleDivider,kind:SketchDividerPreview["kind"]) {
    try {
      if(!current(key))return;
      if(key.ticket&&kind!=="split")return;
      const proposed=key.ticket ? [...key.scene.sketchRectangleOwners,{...key.owner,divider}] :
        key.scene.sketchRectangleOwners.map(o=>o===key.owner?{...o,divider}:o);
      const owners=decodeSketchRectangleOwners({format:sketchRectangleOwnerFormat(proposed),owners:proposed});
      const owner=owners.find(o=>o.meshId===key.owner.meshId)!;
      const mesh=freezeMesh(buildSketchRectangleMesh(owner,key.source));
      const receipt=Object.freeze({kind,source:key.source,mesh});
      if(!current(key))return;
      pending={key,receipt,rendered:false,patch:{sketchRectangleOwners:owners,
        sceneMeshes:key.scene.sceneMeshes.map(m=>m===key.source?mesh:m),selectedMeshIds:[key.source.id],selectedCurveIds:[]}};
      return receipt;
    } catch {return;}
  }
  function previewSplit(a:SketchDividerRimPick,b:SketchDividerRimPick) {
    pending=undefined;
    const left=rims.get(a),right=rims.get(b);
    if(!left||!right||left.owner!==right.owner||!current(left)||!current(right))return;
    const ids=left.owner.outer.boundary.edgeIds;
    const i=ids.indexOf(a.edgeId),j=ids.indexOf(b.edgeId);
    if(Math.abs(i-j)!==2)return;
    const id=host.allocateId, two=()=>[id(),id()] as const;
    return make(left,{anchors:i<j?[a,b]:[b,a],cornerIds:[id(),id(),id(),id()],heights:[0,0],
      ids:{newVertices:two(),splitEdges:[two(),two()],dividerEdge:id(),newRegions:two()},
      step:{regionId:id(),farSeamEdgeId:id(),riserEdgeIds:two()}},"split");
  }
  function previewPull(pick:SketchDividerRegionPick,delta:number) {
    pending=undefined;
    const key=tops.get(pick), base=key?.owner.divider;
    if(!key||!base||!current(key)||!Number.isFinite(delta)||delta===0)return;
    const i=base.ids.newRegions.indexOf(pick.regionId), h=base.heights[i]!+delta;
    if(i<0||h===base.heights[i])return;
    return make(key,{...base,heights:i===0?[h,base.heights[1]]:[base.heights[0],h]},"pull");
  }
  function markRendered(receipt:SketchDividerPreview) {
    if(pending?.receipt!==receipt||!current(pending.key))return false;
    pending.rendered=true;return true;
  }
  function confirmCandidate(receipt:SketchDividerPreview,needsRender:boolean) {
    const s=pending;
    if(s?.receipt!==receipt||(needsRender&&!s.rendered))return false;
    pending=undefined;
    if(!current(s.key))return false;
    try {
      const {sceneMeshes,sketchRectangleOwners:owners}=s.patch;
      // Use the host's full Save state before any authority or history is changed.
      const codec=readySketchRectangleProjectCodec();
      if(!codec)return false;
      const checked=codec.deserializeSketchRectangleProject(codec.serializeSketchRectangleProject(host.project(sceneMeshes!),owners!));
      if(!checked.ok||JSON.stringify(encodeSketchRectangleOwners(checked.owners))!==JSON.stringify(encodeSketchRectangleOwners(owners!))||
        !current(s.key))return false;
      return s.key.ticket ? store.commitAuthoredRectangleDivider(s.key.ticket,s.key,owners!,receipt.mesh,host.capture,host.publish)
        : store.commit(s.patch,host.capture,next=>host.publish(s.patch,next),"record");
    } catch {return false;}
  }
  // The Pencil's deliberate second rim click confirms the line's contact.
  // It never claims an unpainted Push/Pull preview was rendered.
  function splitAtClick(a:SketchDividerRimPick,b:SketchDividerRimPick) {
    const receipt=previewSplit(a,b);
    return receipt ? confirmCandidate(receipt,false) : false;
  }
  const confirm=(receipt:SketchDividerPreview)=>confirmCandidate(receipt,true);
  function cancel(){pending=undefined;epoch={};}
  return {authoredRim,captureRim,captureRegion,previewSplit,splitAtClick,previewPull,markRendered,confirm,cancel};
}
