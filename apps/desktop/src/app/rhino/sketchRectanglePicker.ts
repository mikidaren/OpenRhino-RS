import type {TriMeshData,Vec3} from "../../types/blueprint";
import type {InteractionProfile} from "../../viewport/interactionProfile";
import type {SketchPullHost,RectangleRegionReceipt} from "../../viewport/sketchPullInput";
import {crossPt,normalizePt,subPt} from "../../core/geometry/math";
import type {DocumentStore} from "../documentStore";
import type {DocSnapshot} from "../types";
import {rectangleInsetGeometry} from "../../core/geometry/rectangleInsetPull";
import type {createSketchRectangleDividerEditor,SketchDividerPreview} from "../sketchRectangleDividerEdit";
import {type createSketchRectangleRegionStore,pickSketchRectangleRegion,type RectangleRegionTarget,type RectangleRegionEdit} from "./sketchRectangleRegionStore";

type Geometry = NonNullable<ReturnType<typeof rectangleInsetGeometry>>;
type Operation = "offset" | "centerPull";
type Scope = {
  profile: InteractionProfile;
  session: object;
  revision: number;
  busy: boolean;
  registry: object | null;
  /** Stable for one projection/clipping/pointer-owner context. Replacing it
   * irrevocably invalidates a picked operation even if the scene is unchanged. */
  viewLease: object;
};
export interface RectangleRegionToolHost<Owner> {
  scope(): Scope;
  target(meshId: string): RectangleRegionTarget<Owner> | undefined;
  /** Publish geometry + its persisted authority together, through one recorded transaction.
   * No history checkpoint or temporary scene object may be created during preview. */
  commit(edit: RectangleRegionEdit<Owner>): boolean;
}
type Receipt = Readonly<{ geometry: Geometry; amount: number }>;
function freezeGeometry(g: Geometry) {
  for(const values of [g.positions,g.normals,g.edges]) {
    for(const p of values) Object.freeze(p);
    Object.freeze(values);
  }
  Object.freeze(g.indices);
  Object.freeze(g.triangleRegions.ring);
  Object.freeze(g.triangleRegions.center);
  for(const pair of g.triangleRegions.walls) Object.freeze(pair);
  Object.freeze(g.triangleRegions.walls);
  Object.freeze(g.triangleRegions);
  return Object.freeze(g);
}

export function armSketchRectangleRegionTool<Owner extends object>(
  operation: Operation, host: RectangleRegionToolHost<Owner>,
) {
  const start = {...host.scope()};
  const eligible = (s: Scope) => s.profile === "sketchup" && !s.busy && s.registry === null
    && s.session === start.session && s.revision === start.revision && s.viewLease === start.viewLease;
  if (!eligible(start)) return;
  let closed=false, target: RectangleRegionTarget<Owner>|undefined;
  let staged: Receipt|undefined, rendered: Receipt|undefined;
  function cancel() {
    closed=true;
    target=staged=rendered=undefined;
  }
  function current() {
    if(closed) return false;
    if(!eligible(host.scope())) {
      cancel();
      return false;
    }
    if(target) {
      const t=host.target(target.meshId);
      if(!t?.editable || t.owner!==target.owner || t.sourceRegionId!==target.sourceRegionId || t.centerRegionId!==target.centerRegionId ||
          t.inset!==target.inset || t.height!==target.height) {
        cancel();
        return false;
      }
    }
    return true;
  }
  function select(meshId: string, region: { kind: "source"|"center"|"ring"|"wall"; id: string }) {
    if(!current()||target) return "unavailable";
    const next=host.target(meshId);
    if(!next?.editable || next.meshId!==meshId) return "unsupported-owner";
    if(operation==="offset") {
      if(region.kind!=="source" || region.id!==next.sourceRegionId || next.inset!==undefined) return "unsupported-region";
    } else {
      if(region.kind==="ring" || region.kind==="wall") return "unsupported-region";
      if(region.kind!=="center" || !next.centerRegionId || next.centerRegionId!==region.id ||
          next.inset===undefined) return "unsupported-owner";
      if ((next.height??0)!==0) return "unsupported-region";
    }
    target=next;
    return "selected";
  }
  function preview(amount: number): Receipt|undefined {
    if(!current()||!target) return;
    staged=rendered=undefined;
    // This pilot permits one signed lift of a certified flat center.
    const height=operation==="offset"?0:amount;
    if(amount===0 || !Number.isFinite(amount)) return;
    const geometry=rectangleInsetGeometry(target.corners,operation==="offset"?amount:target.inset!,height);
    if(!geometry) return;
    staged=Object.freeze({ geometry:freezeGeometry(geometry), amount });
    return staged;
  }
  function markRendered(receipt: Receipt): boolean {
    if(!current() || !staged || staged!==receipt) return false;
    rendered=receipt;
    return true;
  }
  function confirm(receipt: Receipt): boolean {
    if(!current() || !target || receipt!==rendered) return false;
    const {owner,meshId}=target;
    const inset=operation==="offset"?receipt.amount:target.inset!;
    const height=operation==="offset"?0:receipt.amount;
    cancel(); // One-shot before crossing into the store.
    return host.commit({operation,owner,meshId,inset,height,geometry:receipt.geometry});
  }
  return { select,preview,markRendered,confirm,cancel,get phase() {
    return !current()?"closed":!target?"pick":rendered?"confirm":"preview";
  } };
}

interface Host<E> {
  adapter():ReturnType<typeof createSketchRectangleRegionStore<E>>|null;
  supported?(source:TriMeshData):boolean;
  divider?(lease:()=>object|undefined):ReturnType<typeof createSketchRectangleDividerEditor<E>>|undefined;
  store:DocumentStore<E>;
  busy():boolean;
  profile():InteractionProfile;
  editable(source:TriMeshData):boolean;
  capture():E;
  publish(patch:Partial<DocSnapshot>,next:ReturnType<DocumentStore<E>["getSnapshot"]>):void;
}
export function createSketchRectanglePicker<E>(host:Host<E>):NonNullable<SketchPullHost["rectangleRegion"]> {
  const {store}=host;
  return(source,triangle,operation)=>{
    const supported=()=>host.supported?.(source)!==false;
    if(!supported())return {kind:"denied"};
    const pinView=()=>{
      const {session,revision,marker}=store;
      return ()=>supported()&&host.profile()==="sketchup"&&!host.busy()&&host.editable(source)&&
        store.session===session&&store.revision===revision&&store.marker===marker;
    };
    const owner=store.getSnapshot().sketchRectangleOwners.find(o=>o.meshId===source.id);
    if(owner?.divider) {
      // A known V3 shell must never reenter the generic whole-face promotion.
      if(operation!=="centerPull")return {kind:"denied"};
      const view={}, live=pinView();
      let closed=false;
      const current=()=>!closed&&live();
      const editor=host.divider?.(()=>current()?view:undefined);
      const pick=editor?.captureRegion(source,triangle);
      if(!editor||!pick)return {kind:"denied"};
      let sample:SketchDividerPreview|undefined,entry:RectangleRegionReceipt|undefined;
      const [x,y,z]=pick.planePoint;
      return {kind:"editable",tool:{corners:[{x,y,z}],normal:[...pick.normal],get closed(){return !current();},
        cancel(){closed=true;editor.cancel();},
        preview(distance){
          sample=editor.previewPull(pick,distance??0);
          return entry=sample&&distance!==null?{mesh:sample.mesh,distance}:undefined;
        },
        markRendered(receipt){return receipt===entry&&Boolean(sample&&editor.markRendered(sample));},
        confirm(receipt){
          if(receipt!==entry||!sample||!current())return false;
          const ok=editor.confirm(sample);closed=true;return ok;
        },
      }};
    }
    const adapter=host.adapter(),hit=pickSketchRectangleRegion(store.getSnapshot(),source,triangle);
    if(hit.kind==="ordinary"||hit.kind==="denied")return hit;
    const target=adapter?.target(source.id);
    if(!adapter||!target?.editable)return {kind:"denied"};
    const [a,b,,d]=target.owner.outer.boundary.corners;
    const normal=normalizePt(crossPt(subPt([...b],[...a]),subPt([...d],[...a])));
    if(hit.kind==="source"&&operation==="centerPull"){
      const live=pinView();
      let sample:ReturnType<typeof store.prepareSketchRectanglePromotion>,displayed:RectangleRegionReceipt|undefined,
        entry:RectangleRegionReceipt|undefined,closed=false;
      const current=()=>!closed&&live();
      const cancel=()=>{closed=true;if(sample)store.cancelSketchRectanglePromotion(sample);sample=displayed=entry=undefined;};
      return {kind:"editable",tool:{corners:target.corners,normal,get closed(){return !current();},cancel,
        preview(distance){
          if(sample)store.cancelSketchRectanglePromotion(sample);
          displayed=entry=undefined;
          sample=current()&&distance!==null?store.prepareSketchRectanglePromotion(source,distance):undefined;
          return entry=sample&&{mesh:sample.mesh,distance:sample.distance};
        },
        markRendered(receipt){if(!current()||receipt!==entry)return false;displayed=receipt;return true;},
        confirm(receipt){
          if(!current()||receipt!==displayed||!sample)return false;
          closed=true;return store.commitSketchRectanglePromotion(sample,host.capture,host.publish);
        },
      }};
    }
    const viewLease={}; // The focused viewport controller owns all projection/clipping invalidation.
    const arm=armSketchRectangleRegionTool(operation,{...adapter,scope:()=>({
      profile:host.profile(),session:store.session,revision:store.revision,registry:store.getSnapshot().exactRegistry,
      viewLease,busy:!supported()||host.busy(),
    })});
    if(!arm||arm.select(source.id,hit)!=="selected")return {kind:"denied"};
    let sample:ReturnType<typeof arm.preview>,entry:RectangleRegionReceipt|undefined;
    return {kind:"editable",tool:{corners:target.corners,normal,get closed(){return arm.phase==="closed";},cancel:arm.cancel,
      preview(distance){
        sample=arm.preview(distance??0);
        if(!sample)return entry=undefined;
        const {positions,normals,indices,edges}=sample.geometry;
        return entry={mesh:{...source,positions,normals,indices,edges},distance:sample.amount};
      },
      markRendered(receipt){return receipt===entry&&Boolean(sample&&arm.markRendered(sample));},
      confirm(receipt){return receipt===entry&&Boolean(sample&&arm.confirm(sample));},
    }};
  };
}
