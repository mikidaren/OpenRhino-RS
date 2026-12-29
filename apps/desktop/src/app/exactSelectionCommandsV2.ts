import type {KernelReadLeaseV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelViewportV2Binding,ExactRootSelectionFilterV2,ExactRootSelectionResultV2} from "../viewport/kernelReadDisplay";

type Ports=Readonly<{
  readCandidates:(filter:ExactRootSelectionFilterV2,onlyIds?:ReadonlySet<string>)=>Readonly<{binding:KernelViewportV2Binding;result:ExactRootSelectionResultV2}>|undefined;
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
  const filter=name==="SelCrv"||curveSubtype?"curve":name==="SelPt"?"point":name==="SelSubD"||name==="SelAll"||name==="Invert"||name==="SelLast"?"all":undefined;
  const reject=(reason:string)=>{ports.log("info",name+": "+reason+" No selection changed.");return true;};
  if(name==="SelSrf"||name==="SelPolysrf")return reject("Native surface and polysurface classification is unavailable.");
  if(!filter)return false;
  const snapshot=ports.picks.get(),view=ports.currentView(),lease=ports.currentLease();
  if(!view||!lease||view.documentId!==lease.documentId||view.revision!==lease.revision)
    return reject("Current exact document is unavailable.");
  if(name!=="SelLast"&&(snapshot.subObjects?.length||snapshot.body?.intent==="subObject"))return reject("Exit sub-object selection first.");
  const ids=name==="SelLast"?new Set(ports.lastPublishedIds?.()??[]):undefined;
  if(ids?.size===0)return reject("No recent exact edit in this document.");
  const read=ports.readCandidates(filter,ids);
  if(!read||read.binding.view!==view)return reject("Current exact viewport is unavailable.");
  const {binding,result}=read;
  if(result.kind==="refused")return reject(result.reason);
  const {bodies,curves,points}=result.hits;
  if(!bodies.every(binding.ownsBody)||!curves.every(binding.ownsCurve)||!(points??[]).every(binding.ownsPoint))
    return reject("Renderer selection authority expired.");
  let selected=result.hits;
  if(curveSubtype){
    const cacheById=new Map((view.curveCaches??[]).map(c=>[c.entityId,c]));
    const isClosed=(pos:readonly (readonly [number,number,number])[])=>{
      if(pos.length<3)return false;
      const a=pos[0]!,b=pos[pos.length-1]!;
      return Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2])<=1e-6;
    };
    const matched=curves.filter(p=>{
      const c=cacheById.get(p.entityId);if(!c)return false;
      if(name==="SelLine")return c.representation==="line";
      if(name==="SelPolyline")return c.representation==="nurbs_polyline"||c.representation==="conic_polyline";
      return name==="SelClosedCrv"?isClosed(c.positions):!isClosed(c.positions);
    });
    selected={bodies:[],curves:matched,points:[]};
  }
  if(name==="SelSubD"){
    const subdIds=new Set(view.caches.filter(c=>c.bodyClass==="subd").map(c=>c.bodyId));
    selected={bodies:bodies.filter(p=>subdIds.has(p.bodyId)),curves:[],points:[]};
  }
  if(ids){
    const matchedBodies=bodies.filter(p=>ids.has(p.bodyId));
    const matchedCurves=curves.filter(p=>ids.has(p.entityId));
    const matchedPoints=points?.filter(p=>ids.has(p.entityId));
    if(matchedBodies.length+matchedCurves.length+(matchedPoints?.length??0)===0)
      return reject("No accessible recent exact objects. Check hidden or locked layers.");
    selected={bodies:matchedBodies,curves:matchedCurves,points:matchedPoints};
  }
  if(name==="Invert"){
    if(snapshot.view&&snapshot.view!==view)return reject("The prior selection is stale.");
    const priorBodies=snapshot.group?.bodies??(snapshot.body?[snapshot.body.pick]:[]);
    const priorCurves=snapshot.group?.curves??(snapshot.curve?[snapshot.curve]:[]);
    const priorPoints=snapshot.group?.points??[];
    const bodyIds=new Set(bodies.map(p=>p.bodyId)),curveIds=new Set(curves.map(p=>p.entityId)),pointIds=new Set(points?.map(p=>p.entityId));
    if(!priorBodies.every(p=>bodyIds.has(p.bodyId)&&binding.bodyEditSelection(p))||
      !priorCurves.every(p=>curveIds.has(p.entityId)&&binding.ownsCurve(p))||
      !priorPoints.every(p=>pointIds.has(p.entityId)&&binding.ownsPoint(p)))
      return reject("The prior whole-object selection cannot be verified.");
    const b=new Set(priorBodies.map(p=>p.bodyId)),c=new Set(priorCurves.map(p=>p.entityId)),s=new Set(priorPoints.map(p=>p.entityId));
    selected={bodies:bodies.filter(p=>!b.has(p.bodyId)),curves:curves.filter(p=>!c.has(p.entityId)),points:points?.filter(p=>!s.has(p.entityId))};
  }
  if(ports.picks.get()!==snapshot||ports.currentView()!==view||
    ports.currentLease()?.documentId!==lease.documentId||ports.currentLease()?.revision!==lease.revision)
    return reject("Current document or selection changed.");
  ports.picks.marquee(view,selected,"replace");
  ports.log("result",name+": "+(selected.bodies.length+selected.curves.length+(selected.points?.length??0))+" exact whole object(s) selected.");
  return true;
}
