import {readEmission,writeEmission} from "../materials/emission";
import {MaterialLibrary} from "../materials/MaterialLibrary";
import "./nativeMaterials.css";
import {useCallback,useEffect,useRef,useState,useSyncExternalStore} from "react";
import {getArchMaterial} from "../rhino/arch";
import {colors,type Swatch} from "./materialCatalog";
import type {TrayObjectBrush} from "./sketchUpMaterial";
import type {KernelReadProjectionV2,KernelDisplayPickV2} from "./kernelReadProjectionV2";
import {planExactDocumentEditV2,type ExactDocumentEditHostV2,type ExactDocumentGraphV2} from "./exactDocumentEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {SkyControls} from "../viewport/hdri";

type Selection=ReturnType<typeof createExactInteractionSelectionV2>;
type Hit={bodyId:string;face?:string};
type Material=ExactDocumentGraphV2["materials"][number];
export function nativeFinish(brush:TrayObjectBrush):Material {
  const {metalness,roughness,opacity}=brush.appearance??getArchMaterial(brush.materialId);
  const rgb=parseInt(brush.color.slice(1),16);
  const id=crypto.randomUUID();
  return {id,name:brush.name,plugin_id:null,render_material_id:brush.textureId??null,
    diffuse:[rgb>>16,(rgb>>8)&255,rgb&255,0],ambient:[0,0,0,0],emission:writeEmission(id,brush.emission),
    specular:[255,255,255,0],reflection:[255,255,255,0],transparent:[255,255,255,0],
    ior:1.5,reflectivity:metalness,shine:255*(1-roughness),transparency:1-opacity,
    reflection_glossiness:1-roughness,refraction_glossiness:0,fresnel_ior:1.5,
    shareable:true,disable_lighting:false,fresnel:metalness<.5,use_texture_alpha:false};
}
export function projectFinish(m:Material):TrayObjectBrush{
 return {name:m.name,materialId:"default",textureId:m.render_material_id??undefined,
 emission:readEmission(m),
 color:"#"+m.diffuse.slice(0,3).map(x=>x.toString(16).padStart(2,"0")).join(""),
 appearance:{roughness:1-m.reflection_glossiness,metalness:m.reflectivity,opacity:1-m.transparency}};
}
export function readFinish(graph:ExactDocumentGraphV2,hit:Hit,zh:boolean):TrayObjectBrush & {meshId:string}{
  const obj=graph.objects.find(o=>o.entityId===hit.bodyId&&o.owner.kind==="model");
  const layer=graph.layers.find(l=>l.id===obj?.layer);
  const m=graph.materials.find(m=>m.face_bindings?.some(([o,f])=>o===obj?.id&&f===hit.face))??
    graph.materials.find(m=>m.id===(obj?.material_source==="object"?obj.material:layer?.material));
  if(m)return {...projectFinish(m),meshId:hit.bodyId};
  const color="#"+(layer?.color??[187,199,218]).slice(0,3).map(x=>x.toString(16).padStart(2,"0")).join("");
  return {meshId:hit.bodyId,name:(zh?"按图层":"By layer"),color,materialId:"default" as const,
    appearance:{roughness:.75,metalness:0,opacity:1}};
}

type LayerOwner=Readonly<{documentId:string;binding:{current():ExactAuthoringLeaseV2|null|undefined};
  controller:NonNullable<ReturnType<ExactDocumentEditHostV2["owner"]>>}>;
const nativeLayerId=(id:string)=>/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id)&&id!=="00000000-0000-0000-0000-000000000000";

/** A curve-only Rhino document can paint an EXISTING layer, not a face or
 * the loose source curve. No initialization, attach or ordinary fallback. */
export function curveLayerMaterialRoute(view:KernelReadProjectionV2|undefined,published:()=>KernelReadProjectionV2|undefined,
    active:()=>LayerOwner|undefined,ordinarySelected:()=>boolean){
  const graph=view?.documentGraph,owner=active(),lease=owner?.binding.current();
  if(!view||view.caches.length||!view.curveCaches?.length||graph?.status!=="ready"||
     !owner||!lease||owner.documentId!==lease.documentId||lease.documentId!==view.documentId||lease.revision!==view.revision||
     ordinarySelected()||published()!==view)return;
  const byId=new Map(graph.layers.map(row=>[row.id,row]));
  const selectable=(id:string)=>{
    const seen=new Set<string>();let cursor:string|null=id;
    while(cursor!==null){
      const row=byId.get(cursor);
      if(!row||!nativeLayerId(cursor)||seen.has(cursor)||!row.visible||row.locked)return false;
      seen.add(cursor);cursor=row.parent;
    }
    return true;
  };
  const layerIds=new Set(graph.layers.filter(row=>selectable(row.id)).map(row=>row.id));
  if(!layerIds.size)return;
  return {layerIds,async paint(id:string|undefined,value:TrayObjectBrush|null){
    const live=owner.binding.current();
    if(!id||!layerIds.has(id)||active()!==owner||published()!==view||ordinarySelected()||
        live?.documentId!==lease.documentId||live.revision!==lease.revision)
      return {kind:"rejected" as const,code:"staleMaterialLayer"};
    return owner.controller.execute(lease,{type:"document_edit",edit:{kind:"paint",
      edit:{targets:[{kind:"layer",id}],material:value?nativeFinish(value):null}}});
  }};
}

export function planNativePaintEdit(view:KernelReadProjectionV2,value:TrayObjectBrush|null,targets:Hit[],
    clear=false,layer?:string,sharedLayers:string[]=[],whole=false){
    const graph=view.documentGraph?.status==="ready"?view.documentGraph:undefined;
    const byDefaultLayer=layer==="default"||graph?.layers.some(l=>l.id===layer&&l.name.toLowerCase()==="default");
    const includePlain=graph?.layers.some(l=>sharedLayers.includes(l.id)&&l.name.toLowerCase()==="default");
    const ids=layer?(byDefaultLayer?view.caches.map(c=>c.bodyId):[]):[...new Set(targets.map(t=>t.bodyId))];
    if(includePlain){
      const known=new Set([...graph!.objects.map(o=>o.entityId),...ids]);
      for(const c of view.caches)if(!known.has(c.bodyId))ids.push(c.bodyId);
    }
    const plan=planExactDocumentEditV2(view,ids);
    if(!plan)return;
    const objects=new Map(ids.map((id,i)=>[id,plan.objectIds[i]]));
    const rows=layer?[{kind:"layer",id:layer==="default"?plan.graph.layers[0].id:layer}]:targets.map(t=>({
      id:objects.get(t.bodyId),kind:clear?"clear_faces":t.face?"face":"object",
      ...(!clear&&t.face?{face:t.face}:{})}));
    return {targets:[...rows,...(whole?ids.map(id=>({kind:"clear_faces",id:objects.get(id)})):[]),...sharedLayers.map(id=>({kind:"layer",id}))],material:value?nativeFinish(value):null,
      initialize:plan.setup.find(s=>s.kind==="initialize")?.edit,
      attach:plan.setup.find(s=>s.kind==="attach")?.edit};
}

export function nativeBrushHits(view:KernelReadProjectionV2,ps:readonly KernelDisplayPickV2[],whole:boolean):Hit[]{
    const graph=view.documentGraph?.status==="ready"?view.documentGraph:undefined;
    const wanted=new Set(ps.map(p=>p.bodyId));
    const faces=new Map(view.caches.filter(c=>wanted.has(c.bodyId)&&(whole||c.bodyClass!=="subd")).map(c=>[c.bodyId,new Set(c.triangleFaceIds)]));
    const definitionMembers=new Set(graph?.objects.filter(o=>o.owner.kind!=="model").map(o=>o.entityId));
    const valid=ps.filter(p=>p.kind==="face"&&p.documentId===view.documentId&&p.revision===view.revision&&
        faces.get(p.bodyId)?.has(p.id)&&!definitionMembers.has(p.bodyId));
    return [...new Map(valid.map(p=>[JSON.stringify([p.bodyId,whole?null:p.id]),{bodyId:p.bodyId,...(!whole?{face:p.id}:{})}])).values()];
}

type NativeBrushQueueState={brush:TrayObjectBrush|null;documentId:string|undefined;tail:Promise<void>;revisions:Map<number,number>};
/** Serialized appearance-only revision transitions, never a geometry rebase. */
export function enqueueNativeBrushPaint(state:NativeBrushQueueState,host:ExactDocumentEditHostV2,
    ps:readonly KernelDisplayPickV2[],whole:boolean,isCurrent:()=>boolean,report:(message:string)=>void,zh:boolean){
  state.tail=state.tail.then(async()=>{
        if(!isCurrent()||!state.brush)return;
        const live=host.view(),owner=host.owner();
        if(!live||!owner||live.documentId!==state.documentId)return;
        const advance=(revision:number)=>{
          while(revision<live.revision&&state.revisions.has(revision))revision=state.revisions.get(revision)!;
          return revision===live.revision;
        };
        const hits=nativeBrushHits(live,ps.filter(p=>p.documentId===live.documentId&&advance(p.revision))
          .map(p=>({...p,revision:live.revision})),whole);
        if(!hits.length)return;
        const edit=planNativePaintEdit(live,state.brush,hits,false,undefined,[],whole);
        if(!edit)return report(zh?"请重新选择可编辑对象":"Reselect an editable object");
        const result=await owner.execute({documentId:live.documentId,revision:live.revision},
          {type:"document_edit",edit:{kind:"paint",edit}});
        if(result.kind==="published"&&result.revision>live.revision)state.revisions.set(live.revision,result.revision);
        else if(result.kind==="rejected")report(result.message??result.code??(zh?"无法应用材质":"Cannot apply material"));
      }).catch(()=>report(zh?"无法应用材质":"Cannot apply material"));
  return state.tail;
}

export function useNativeMaterials(host:ExactDocumentEditHostV2,picks:Selection,visible:boolean,su:boolean,zh:boolean,
    report:(message:string)=>void){
  const snap=useSyncExternalStore(picks.subscribe,()=>visible?picks.get():undefined);
  const view=host.view(),graph=view?.documentGraph?.status==="ready"?view.documentGraph:undefined;
  const current=snap?.view===view?snap:undefined;
  const sub=current?.subObjects??(current?.body?.intent==="subObject"?[current.body.pick]:undefined);
  const hits:Hit[]=sub?sub.filter(p=>p.kind==="face").map(p=>({bodyId:p.bodyId,face:p.id})):
    (current?.group?.bodies??(current?.body?[current.body.pick]:[])).map(p=>({bodyId:p.bodyId}));
  const [brush,arm]=useState<TrayObjectBrush|null>(null);
  // Rapid independent bucket gestures serialize through the native authority.
  // Only revisions actually produced by this brush's own appearance edits
  // may advance a captured topology receipt; arbitrary intervening edits may not.
  const queue=useRef({brush,documentId:view?.documentId,tail:Promise.resolve(),revisions:new Map<number,number>()});
  if(queue.current.brush!==brush||queue.current.documentId!==view?.documentId)
    queue.current={brush,documentId:view?.documentId,tail:Promise.resolve(),revisions:new Map()};

  const [sampling,sample]=useState(false);
  const [picked,setPicked]=useState<TrayObjectBrush|null>(null);
  const stop=()=>{queue.current={brush:null,documentId:view?.documentId,tail:Promise.resolve(),revisions:new Map()};arm(null);sample(false);};
  useEffect(()=>{stop();setPicked(null);},[view?.documentId,su,visible]);
  useEffect(()=>{
    if(!brush&&!sampling)return;
    const key=(e:KeyboardEvent)=>{if(e.key==="Escape")stop();};
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  },[brush,sampling]);
  async function paint(value:TrayObjectBrush|null,targets=hits,clear=false,layer?:string,sharedLayers:string[]=[],whole=false){
    if(!view||(!targets.length&&!layer&&!sharedLayers.length))return;
    const owner=host.owner(),edit=planNativePaintEdit(view,value,targets,clear,layer,sharedLayers,whole);
    if(!edit||!owner)return report(zh?"请重新选择可编辑对象":"Reselect an editable object");
    const result=await owner.execute({documentId:view.documentId,revision:view.revision},
      {type:"document_edit",edit:{kind:"paint",edit}});
    if(result.kind==="rejected")report(result.message??result.code??(zh?"无法应用材质":"Cannot apply material"));
  }
  const selected=graph&&hits.length===1?readFinish(graph,hits[0],zh):null;
  return {graph,hits,paint,report,selected,stop,armed:!!brush||sampling,
    click:useCallback((_id:string|null,p?:KernelDisplayPickV2)=>{
      if(!p||p.documentId!==view?.documentId||p.revision!==view.revision)return;
      const hit={bodyId:p.bodyId,face:p.id};
      if(sampling){if(graph)setPicked(readFinish(graph,hit,zh));stop();}
      else if(brush)void paint(brush,[hit]);
    },[brush,sampling,view,zh]),
    paintPicks:useCallback((ps:readonly KernelDisplayPickV2[],whole:boolean)=>{
      if(!brush||!ps.length)return;
      const state=queue.current;
      void enqueueNativeBrushPaint(state,host,ps,whole,()=>queue.current===state&&state.brush===brush,report,zh);
    },[brush,view?.documentId,zh]),
    tray:{project:graph?.materials.map(projectFinish),canApply:!!hits.length,selectedMaterial:selected,pickedMaterial:picked,
      picking:sampling,onPickMaterial:()=>{stop();sample(!sampling);},
      onApply:(b:TrayObjectBrush)=>{stop();void paint(b);},
      onEdit:(edit:{name:string;color:string})=>{if(selected)void paint({...selected,...edit});},
      objectPainting:!!brush,onArmObjectPaint:(b:TrayObjectBrush)=>{sample(false);arm(b);},
      onCancelObjectPaint:stop,facePaint:true,onClearFaces:()=>{stop();void paint(null,hits,true);}},
  };
}

export function RhinoMaterials({api,zh,render,layerOnly}:{api:ReturnType<typeof useNativeMaterials>;zh:boolean;render:()=>void;layerOnly?:ReturnType<typeof curveLayerMaterialRoute>}){
  const [layer,setLayer]=useState("");
  const [active,setActive]=useState("");
  const tr=(en:string,cn:string)=>zh?cn:en;
  const layers=layerOnly?(api.graph?.layers.filter(l=>layerOnly.layerIds.has(l.id))??[]):(api.graph?.layers??[{id:"default",name:"Default"}]);
  const target=layers.find(l=>l.id===layer);
  const paint=(value:TrayObjectBrush|null)=>{
    if(!layerOnly){void api.paint(value,api.hits,false,target?.id);return;}
    void layerOnly.paint(target?.id,value).then(r=>{if(r.kind==="rejected")api.report(r.code??tr("Layer paint refused","图层材质未应用"));
      else if(r.kind!=="published"&&r.kind!=="unchanged")api.report(tr("Layer paint not confirmed","未确认图层材质变更"));});
  };
  const apply=(s:Swatch)=>{
    setActive(s[2]);
    paint({name:tr(s[0],s[1]),color:s[2],materialId:s[3]??"default"});
  };
  const disabled=!target&&(!!layerOnly||!api.hits.length);
  const chips=<div style={{display:"grid",gap:4,gridTemplateColumns:"repeat(7,1fr)"}}>
    {colors.map(s=><button key={s[2]} type="button" disabled={disabled} title={tr(s[0],s[1])} aria-label={tr(s[0],s[1])}
      onClick={()=>apply(s)} style={{minWidth:0,padding:0,background:s[2],height:25,border:active===s[2]?"2px solid #3498db":"1px solid #8886"}}/>)}
  </div>;
  return <section className="native-finishes" style={{display:"grid",gap:8,fontSize:12}}>
    <b>{tr("Materials","材质")} · {target?.name??api.selected?.name??(disabled?(layerOnly?tr("Select a layer","请选择图层"):tr("Select objects or faces","请选择对象或子面")):api.hits.length)}</b>
    <select style={{color:"#19202b",background:"#edf1f5",height:27}} value={target?.id??""} onChange={e=>setLayer(e.target.value)}>
      <option value="">{layerOnly?tr("Select a layer","请选择图层"):tr("Apply to selection","赋给选中对象或子面")}</option>
      {layers.map(l=><option key={l.id} value={l.id}>{tr("Layer","图层")} · {l.name}</option>)}
    </select>
    <MaterialLibrary zh={zh} choose={paint} disabled={disabled} project={api.tray.project} active={api.selected??undefined}/>
    <b>{tr("Colors","颜色")}</b>{chips}
    <button disabled={disabled} onClick={()=>paint(null)}>{target?tr("Reset layer","重置图层材质"):api.hits.some(t=>t.face)?tr("Inherit object","继承对象材质"):tr("By layer","按图层")}</button>
    {!target&&!layerOnly&&<button disabled={disabled} onClick={api.tray.onClearFaces}>{tr("Clear face overrides","清除单面覆盖")}</button>}
    <SkyControls zh={zh}/><button onClick={render}>{tr("Rendered view","切换到渲染模式")}</button>
  </section>;
}
