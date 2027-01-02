import type {KernelReadLeaseV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {ownsExactRootOccurrenceSelectionV2,type KernelViewportV2Binding,type ExactRootSelectionFilterV2,type ExactRootSelectionResultV2,type ExactRootSelectionPurposeV2} from "../viewport/kernelReadDisplay";

import {exactGroupPickSetsV2} from "./exactGroupEditV2";

type Ports=Readonly<{
  readCandidates:(filter:ExactRootSelectionFilterV2,onlyIds?:ReadonlySet<string>,purpose?:ExactRootSelectionPurposeV2)=>Readonly<{binding:KernelViewportV2Binding;result:ExactRootSelectionResultV2}>|undefined;
  currentView:()=>KernelReadProjectionV2|undefined;
  currentLease:()=>KernelReadLeaseV2|undefined;
  picks:ReturnType<typeof createExactInteractionSelectionV2>;
  lastPublishedIds?:()=>readonly string[];
  log:(level:"info"|"error"|"result",message:string)=>void;
}>;

/** Select only renderer-proven whole native objects. No model requests,
 * legacy selected IDs, fake topology classification, or native hit claim.
 * Failure leaves the prior selection intact. */
export function dispatchExactSelectionCommandV2(name:string,ports:Ports):boolean {
  const curveSubtype=name==="SelLine"||name==="SelPolyline"||name==="SelOpenCrv"||name==="SelClosedCrv";
  const filter=name==="SelCrv"||curveSubtype?"curve":name==="SelPt"?"point":name==="SelSubD"||name==="SelSrf"||name==="SelPolysrf"?"body":name==="SelBlockInstance"?"instance":name==="SelAll"||name==="Invert"||name==="SelLast"?"all":undefined;
  const reject=(reason:string)=>{ports.log("info",name+": "+reason+" No selection changed.");return true;};
  if(!filter)return false;
  const snapshot=ports.picks.get(),view=ports.currentView(),lease=ports.currentLease();
  if(!view||!lease||view.documentId!==lease.documentId||view.revision!==lease.revision)
    return reject("Current exact document is unavailable.");
  const componentSelection=!!(snapshot.subObjects?.length||snapshot.body?.intent==="subObject");
  if(name!=="SelLast"&&name!=="SelSubD"&&componentSelection)return reject("Exit sub-object selection first.");
  const ids=name==="SelLast"?new Set(ports.lastPublishedIds?.()??[]):undefined;
  if(ids?.size===0)return reject("No recent exact edit in this document.");
  const cacheById=new Map((view.curveCaches??[]).map(c=>[c.entityId,c]));
  const bodyById=new Map(view.caches.map(c=>[c.bodyId,c]));
  let unknownClassification=false;
  const matches:ExactRootSelectionPurposeV2["matches"]=curveSubtype?(id,kind)=>{
    if(kind!=="curve")return false;
    const c=cacheById.get(id);if(!c)return false;
    const native=c.nativeSelection;
    if(name==="SelLine")return native?native.kind==="line":c.representation==="line";
    if(name==="SelPolyline"){
      if(native)return native.kind==="polyline";
      if(c.representation==="line"||c.representation==="conic_polyline")return false;
      unknownClassification=true;return false;
    }
    if(native)return name==="SelClosedCrv"?native.closed:!native.closed;
    if(c.representation==="line")return name==="SelOpenCrv";
    unknownClassification=true;return false;
  }:name==="SelSubD"||name==="SelSrf"||name==="SelPolysrf"?(id,kind)=>{
    if(kind!=="body")return false;
    const body=bodyById.get(id);if(!body)return false;
    if(name==="SelSubD")return body.bodyClass==="subd";
    if(body.bodyClass==="subd")return false;
    const native=body.nativeSelection;
    if(!native){unknownClassification=true;return false;}
    return native.kind===(name==="SelSrf"?"surface":"polysurface");
  }:undefined;
  const read=ports.readCandidates(filter,ids,{matches});
  if(!read||read.binding.view!==view)return reject("Current exact viewport is unavailable.");
  const {binding,result}=read;
  if(result.kind==="refused")return reject(result.reason);
  if(unknownClassification)return reject("Native object classification is unavailable in this kernel. No objects were partially selected.");
  const {bodies,curves,points,drawingOccurrences}=result.hits;
  if(!bodies.every(binding.ownsBody)||!curves.every(binding.ownsCurve)||!(points??[]).every(binding.ownsPoint)||
    !ownsExactRootOccurrenceSelectionV2(binding,result.hits))
    return reject("Renderer selection authority expired.");
  // SelSubD explicitly leaves component selection only when a native root
  // can replace it; a disabled filter or excluded layer cannot consume it.
  if(name==="SelSubD"&&componentSelection&&!bodies.length)return reject("No selectable native SubD objects.");
  let selected=result.hits;
  if(ids&&!(bodies.length+curves.length+(points?.length??0)+(drawingOccurrences?.length??0)))
    return reject("No accessible recent exact objects. Check hidden or locked layers.");
  if(name==="Invert"){
    if(snapshot.view&&snapshot.view!==view)return reject("The prior selection is stale.");
    const priorBodies=snapshot.group?.bodies??(snapshot.body?[snapshot.body.pick]:[]);
    const priorCurves=snapshot.group?.curves??(snapshot.curve?[snapshot.curve]:[]);
    const priorPoints=snapshot.group?.points??[];
    const priorInstances=snapshot.drawingOccurrences??[];
    const instanceIds=new Set(drawingOccurrences??[]);
    const bodyIds=new Set(bodies.map(p=>p.bodyId)),curveIds=new Set(curves.map(p=>p.entityId)),pointIds=new Set(points?.map(p=>p.entityId));
    if(!priorBodies.every(p=>bodyIds.has(p.bodyId)&&binding.bodyEditSelection(p))||
      !priorCurves.every(p=>curveIds.has(p.entityId)&&binding.ownsCurve(p))||
      !priorPoints.every(p=>pointIds.has(p.entityId)&&binding.ownsPoint(p))||!priorInstances.every(id=>instanceIds.has(id)))
      return reject("The prior whole-object selection cannot be verified.");
    const b=new Set(priorBodies.map(p=>p.bodyId)),c=new Set(priorCurves.map(p=>p.entityId)),s=new Set(priorPoints.map(p=>p.entityId));
    const inst=new Set(priorInstances);
    selected={bodies:bodies.filter(p=>!b.has(p.bodyId)),curves:curves.filter(p=>!c.has(p.entityId)),points:points?.filter(p=>!s.has(p.entityId)),
      drawingOccurrences:drawingOccurrences?.filter(id=>!inst.has(id))};
    const retained=new Set([...selected.bodies.map(p=>p.bodyId),...selected.curves.map(p=>p.entityId),...(selected.points??[]).map(p=>p.entityId),...(selected.drawingOccurrences??[])]);
    if(exactGroupPickSetsV2(view,[...retained],binding.groupEdit?.current(view)).some(group=>group.some(id=>!retained.has(id))))
      return reject("Inverting this selection would split an overlapping group.");
  }
  if(ports.picks.get()!==snapshot||ports.currentView()!==view||
    ports.currentLease()?.documentId!==lease.documentId||ports.currentLease()?.revision!==lease.revision)
    return reject("Current document or selection changed.");
  // Retain the actual renderer occurrence proof, not merely its root IDs.
  // The same committed candidate set covers the Invert-derived subset.
  ports.picks.marquee(view,selected.drawingOccurrences?.length?{...selected,drawingOccurrenceProof:()=>ownsExactRootOccurrenceSelectionV2(binding,result.hits)}:selected,"replace");
  ports.log("result",name+": "+(selected.bodies.length+selected.curves.length+(selected.points?.length??0)+(selected.drawingOccurrences?.length??0))+" exact whole object(s) selected."+(result.skippedGroupSeeds? " "+result.skippedGroupSeeds+" root seed(s) skipped because their group was not wholly selectable.":""));
  return true;
}
