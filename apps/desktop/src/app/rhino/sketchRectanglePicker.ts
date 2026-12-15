import type {TriMeshData} from "../../types/blueprint";
import type {InteractionProfile} from "../../viewport/interactionProfile";
import type {SketchPullHost,RectangleRegionReceipt} from "../../viewport/sketchPullInput";
import {crossPt,normalizePt,subPt} from "../../core/geometry/math";
import type {DocumentStore} from "../documentStore";
import type {DocSnapshot} from "../types";
import {armSketchRectangleRegionTool} from "./sketchRectangleRegionTool";
import type {createSketchRectangleDividerEditor,SketchDividerPreview} from "../sketchRectangleDividerEdit";
import {createSketchRectangleRegionStore,pickSketchRectangleRegion} from "./sketchRectangleRegionStore";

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
    const owner=store.getSnapshot().sketchRectangleOwners.find(o=>o.meshId===source.id);
    if(owner?.divider) {
      // A known V3 shell must never reenter the generic whole-face promotion.
      if(operation!=="centerPull")return {kind:"denied"};
      const {session,revision,marker}=store,view={};
      let closed=false;
      const current=()=>!closed&&supported()&&host.profile()==="sketchup"&&!host.busy()&&host.editable(source)&&
        store.session===session&&store.revision===revision&&store.marker===marker;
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
      const {session,revision,marker}=store;
      let sample:ReturnType<typeof store.prepareSketchRectanglePromotion>,displayed:RectangleRegionReceipt|undefined,
        entry:RectangleRegionReceipt|undefined,closed=false;
      const current=()=>!closed&&supported()&&session===store.session&&revision===store.revision&&marker===store.marker&&
        host.profile()==="sketchup"&&host.editable(source)&&!host.busy();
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
