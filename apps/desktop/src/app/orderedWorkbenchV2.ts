import type {M2Tool} from "./m2ToolPortsV2";
import type {ExactPickGroupV2,createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelDisplayPickV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactCurvePickV2,ExactCurveHitV2} from "../viewport/kernelReadDisplay";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import {createOrderedExactEditV2,type EditHit,type OffsetSourceV2} from "./orderedExactEditV2";

type Snapshot=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
type Binding=ReturnType<typeof bindKernelViewportV2>;
type PointPick=Readonly<{kind:"point";entityId:string;documentId:string;revision:number}>;

/** Only a correlated committed projection, including exact-base merged deltas, is authoritative. */
export function classifyOffsetSourceV2(view:KernelReadProjectionV2|undefined,id:string):OffsetSourceV2 {
  if(!view?.curveCaches?.some(v=>v.entityId===id)||view.documentGraph?.status==="unavailable")return "unknown";
  // Display tessellation cannot tell which native offsets the solver can build.
  if(view.documentGraph?.status==="ready"){
    if(view.documentGraph.objects.some(object=>object.entityId===id))return "bound";
    if(view.documentGraph.sourceOmissions.length)return "unknown";
  }
  return "loose";
}
export function orderedWorkbenchV2(ports:Omit<Parameters<typeof createOrderedExactEditV2>[0],"selected">&{
  makeExtra?(selected:()=>EditHit[],setBooleanSelection:(hits:readonly EditHit[])=>boolean,selectedComponents:()=>EditHit[],
    publishRebuildSelection?: (hits:readonly EditHit[])=>boolean):M2Tool;
  ownsComponent?(pick:KernelDisplayPickV2):boolean;
  publishBooleanPicks?(view:KernelReadProjectionV2,picks:readonly KernelDisplayPickV2[]):boolean;
  publishRebuildPicks?(view:KernelReadProjectionV2,picks:readonly ExactCurvePickV2[]):void;
  selection():Snapshot; binding():Binding|undefined; published():KernelReadProjectionV2|undefined; blocked(id:string):boolean;
}){
  const hit=(kind:EditHit["kind"],id:string,check:()=>boolean):EditHit=>{
    const view=ports.published(),binding=ports.binding();
    const owns=()=>!!binding&&ports.binding()===binding&&view===binding.view&&ports.published()===view&&
      view.documentGraph?.status!=="unavailable"&&!ports.blocked(id)&&check();
    return {kind,id,owns,offsetSource:()=>{
      const l=ports.current();
      return kind==="curve"&&owns()&&view&&l?.documentId===view.documentId&&l.revision===view.revision
        ?classifyOffsetSourceV2(view,id):"unknown";
    }};
  };
  const bodyPicks=new WeakMap<EditHit,KernelDisplayPickV2>();
  const body=(pick:KernelDisplayPickV2)=>{
    const base=hit("body",pick.bodyId,()=>!!ports.binding()?.bodyEditSelection(pick));
    const target=ports.binding()?.projectionTarget(pick);
    const h=target?{...base,projectionFace:target.face,projectionPane:target.pane}:base;bodyPicks.set(h,pick);return h;
  };
  const component=(pick:KernelDisplayPickV2):EditHit|undefined=>{
    if(pick.kind!=="edge"&&pick.kind!=="face")return;
    return {...hit("body",pick.bodyId,()=>ports.ownsComponent?.(pick)===true),component:{kind:pick.kind,id:pick.id}};
  };
  const selectedComponents=()=>{
    const s=ports.selection();
    if(s.view!==ports.published())return [];
    const picks=s.subObjects??(s.body?.intent==="subObject"?[...(s.body.previous?[s.body.previous]:[]),s.body.pick]:[]);
    return picks.flatMap(pick=>component(pick)??[]);
  };
  const setBooleanSelection=(hits:readonly EditHit[])=>{
    const view=ports.published(),binding=ports.binding(),lease=ports.current();
    if(!view||!binding||view!==binding.view||view.documentId!==lease?.documentId||view.revision!==lease.revision)return false;
    const picks=hits.map(h=>h.owns()?bodyPicks.get(h):undefined);
    return picks.every((p):p is KernelDisplayPickV2=>!!p)&&ports.publishBooleanPicks?.(view,picks)===true;
  };
  const curvePicks=new WeakMap<EditHit,ExactCurvePickV2>();
  const curve=(pick:ExactCurvePickV2)=>{
    const exact=hit("curve",pick.entityId,()=>!!ports.binding()?.ownsCurve(pick));
    curvePicks.set(exact,pick);return exact;
  };
  const publishRebuildPicks=ports.publishRebuildPicks;
  const publishRebuildSelection=publishRebuildPicks&&((hits:readonly EditHit[])=>{
    const view=ports.published(),binding=ports.binding(),lease=ports.current();
    if(!view||view!==binding?.view||view.documentId!==lease?.documentId||view.revision!==lease.revision)return false;
    const picks=hits.map(h=>h.owns()?curvePicks.get(h):undefined);
    if(!picks.every((p):p is ExactCurvePickV2=>!!p))return false;
    publishRebuildPicks(view,picks);return true;
  });
  const point=(pick:PointPick)=>hit("point",pick.entityId,()=>{
    const b:Binding & {ownsPoint?:(pick:PointPick)=>boolean}=ports.binding()!;
    return b.ownsPoint?.(pick)===true;
  });
  type Group=ExactPickGroupV2 & {points?:readonly PointPick[]};
  const hits=(group:Group)=>[
    ...group.bodies.map(body),...group.curves.map(curve),...(group.points??[]).map(point)];
  function selected(){
    const s=ports.selection();
    if(s.view!==ports.published()||s.subObjects?.length||s.body?.intent==="subObject")return [];
    return s.group?hits(s.group):s.body?(s.body.previous?[body(s.body.previous),body(s.body.pick)]:[body(s.body.pick)]):s.curve?[curve(s.curve)]:[];
  }
  const resolveCurve=(id:string)=>ports.published()?.curveCaches?.find(c=>c.entityId===id);
  const m1=createOrderedExactEditV2({...ports,selected,resolveCurve}),m2=ports.makeExtra?.(selected,setBooleanSelection,selectedComponents,publishRebuildSelection);
  const tool={start(...args:Parameters<M2Tool["start"]>){return m2?.start(...args)||m1.start(args[0],args[1],args[2],args[3],args[4]);},
    cancel(announce?:boolean){const a=m2?.cancel(announce);return m1.cancel(announce)||!!a;},
    active:()=>!!m2?.active()||m1.active(),managesSelection:()=>m2?.managesSelection?.()===true,finish:()=>m2?.active()?m2.finish():m1.finish(),
    text:(raw:string)=>m2?.active()?m2.text(raw):m1.text(raw),
    pick:(...args:Parameters<typeof m1.pick>)=>m2?.active()?m2.pick(args[0]):m1.pick(...args),
    pickGroup:(...args:Parameters<typeof m1.pickGroup>)=>m2?.active()?!!m2.pickGroup?.(...args):m1.pickGroup(...args)};
  const pickPoint=(pick:PointPick,mode:"replace"|"add"|"remove"|"toggle")=>tool.pickGroup([point(pick)],mode);
  return {...tool,pickPoint,componentPicking:()=>m2?.componentPicking?.(),
    pickComponents(picks:readonly KernelDisplayPickV2[],mode:"add"|"remove"|"replace"){
      const kind=m2?.componentPicking?.();
      const list=kind?picks.flatMap(p=>p.kind===kind?component(p)??[]:[]):[];
      return list.length>0&&!!m2?.pickGroup?.(list,mode);
    },settled:m1.settled,hoverPicking:m1.hoverPicking,invalidatePicked:m1.invalidatePicked,
    hoverPicked:(hit?:ExactCurveHitV2)=>m1.hoverPicked(hit?curve(hit.pick):undefined,hit?.point),
    pickBody:(pick:KernelDisplayPickV2)=>tool.pick(body(pick)),
    pickCurve:(pick:ExactCurvePickV2,world?:KernelReadProjectionV2["caches"][number]["placement"]["origin"])=>tool.pick(curve(pick),world),
    marquee(group:Group,mode:"replace"|"add"|"remove"|"toggle"){
      if(!tool.active())return false;
      // Physical point clicks publish through onExactMarquee, just like modified whole-object clicks.
      if(!group.bodies.length&&!group.curves.length&&group.points?.length===1)return pickPoint(group.points[0],mode);
      return tool.pickGroup(hits(group),mode);
    }};
}
