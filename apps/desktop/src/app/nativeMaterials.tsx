import "./nativeMaterials.css";
import {useCallback,useEffect,useState,useSyncExternalStore} from "react";
import {getArchMaterial} from "../rhino/arch";
import {colors,finishes,type Swatch} from "./materialCatalog";
import type {TrayObjectBrush} from "./sketchUpMaterial";
import type {KernelDisplayPickV2} from "./kernelReadProjectionV2";
import {planExactDocumentEditV2,type ExactDocumentEditHostV2,type ExactDocumentGraphV2} from "./exactDocumentEditV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {SkyControls} from "../viewport/hdri";

type Selection=ReturnType<typeof createExactInteractionSelectionV2>;
type Hit={bodyId:string;face?:string};
type Material=ExactDocumentGraphV2["materials"][number];
export function nativeFinish(brush:TrayObjectBrush):Material {
  const {metalness,roughness,opacity}=brush.appearance??getArchMaterial(brush.materialId);
  const rgb=parseInt(brush.color.slice(1),16);
  return {id:crypto.randomUUID(),name:brush.name,plugin_id:null,render_material_id:null,
    diffuse:[rgb>>16,(rgb>>8)&255,rgb&255,0],ambient:[0,0,0,0],emission:[0,0,0,0],
    specular:[255,255,255,0],reflection:[255,255,255,0],transparent:[255,255,255,0],
    ior:1.5,reflectivity:metalness,shine:255*(1-roughness),transparency:1-opacity,
    reflection_glossiness:1-roughness,refraction_glossiness:0,fresnel_ior:1.5,
    shareable:true,disable_lighting:false,fresnel:metalness<.5,use_texture_alpha:false};
}
export function readFinish(graph:ExactDocumentGraphV2,hit:Hit,zh:boolean){
  const obj=graph.objects.find(o=>o.entityId===hit.bodyId&&o.owner.kind==="model");
  const layer=graph.layers.find(l=>l.id===obj?.layer);
  const m=graph.materials.find(m=>m.face_bindings?.some(([o,f])=>o===obj?.id&&f===hit.face))??
    graph.materials.find(m=>m.id===(obj?.material_source==="object"?obj.material:layer?.material));
  const color="#"+(m?.diffuse??layer?.color??[187,199,218]).slice(0,3).map(x=>x.toString(16).padStart(2,"0")).join("");
  return {meshId:hit.bodyId,name:m?.name??(zh?"按图层":"By layer"),color,materialId:"default" as const,
    appearance:{roughness:1-(m?.reflection_glossiness??.25),metalness:m?.reflectivity??0,opacity:1-(m?.transparency??0)}};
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
  const [sampling,sample]=useState(false);
  const [picked,setPicked]=useState<TrayObjectBrush|null>(null);
  const stop=()=>{arm(null);sample(false);};
  useEffect(()=>{stop();setPicked(null);},[view?.documentId,su,visible]);
  useEffect(()=>{
    if(!brush&&!sampling)return;
    const key=(e:KeyboardEvent)=>{if(e.key==="Escape")stop();};
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  },[brush,sampling]);
  async function paint(value:TrayObjectBrush|null,targets=hits,clear=false,layer?:string){
    if(!view||(!targets.length&&!layer))return;
    const byDefaultLayer=layer==="default"||graph?.layers.some(l=>l.id===layer&&l.name.toLowerCase()==="default");
    const ids=layer?(byDefaultLayer?view.caches.map(c=>c.bodyId):[]):[...new Set(targets.map(t=>t.bodyId))];
    const owner=host.owner();
    const plan=planExactDocumentEditV2(view,ids);
    if(!plan||!owner)return report(zh?"请重新选择可编辑对象":"Reselect an editable object");
    const objects=new Map(ids.map((id,i)=>[id,plan.objectIds[i]]));
    const rows=layer?[{kind:"layer",id:layer==="default"?plan.graph.layers[0].id:layer}]:targets.map(t=>({
      id:objects.get(t.bodyId),kind:clear?"clear_faces":t.face?"face":"object",
      ...(!clear&&t.face?{face:t.face}:{})}));
    const edit={targets:rows,material:value?nativeFinish(value):null,
      initialize:plan.setup.find(s=>s.kind==="initialize")?.edit,
      attach:plan.setup.find(s=>s.kind==="attach")?.edit};
    const result=await owner.execute({documentId:view.documentId,revision:view.revision},
      {type:"document_edit",edit:{kind:"paint",edit}});
    if(result.kind==="rejected")report(result.message??result.code??(zh?"无法应用材质":"Cannot apply material"));
  }
  const selected=graph&&hits.length===1?readFinish(graph,hits[0],zh):null;
  return {graph,hits,paint,selected,stop,armed:!!brush||sampling,
    click:useCallback((_id:string|null,p?:KernelDisplayPickV2)=>{
      if(!p||p.documentId!==view?.documentId||p.revision!==view.revision)return;
      const hit={bodyId:p.bodyId,face:p.id};
      if(sampling){if(graph)setPicked(readFinish(graph,hit,zh));stop();}
      else if(brush)void paint(brush,[hit]);
    },[brush,sampling,view,zh]),
    tray:{canApply:!!hits.length,selectedMaterial:selected,pickedMaterial:picked,
      picking:sampling,onPickMaterial:()=>{arm(null);sample(!sampling);},
      onApply:(b:TrayObjectBrush)=>{stop();void paint(b);},
      onEdit:(edit:{name:string;color:string})=>{if(selected)void paint({...selected,...edit});},
      objectPainting:!!brush,onArmObjectPaint:(b:TrayObjectBrush)=>{sample(false);arm(b);},
      onCancelObjectPaint:stop,facePaint:true,onClearFaces:()=>{stop();void paint(null,hits,true);}},
  };
}

export function RhinoMaterials({api,zh,render}:{api:ReturnType<typeof useNativeMaterials>;zh:boolean;render:()=>void}){
  const [layer,setLayer]=useState("");
  const [active,setActive]=useState("");
  const tr=(en:string,cn:string)=>zh?cn:en;
  const layers=api.graph?.layers??[{id:"default",name:"Default"}];
  const target=layers.find(l=>l.id===layer);
  const apply=(s:Swatch)=>{
    setActive(s[2]);
    void api.paint({name:tr(s[0],s[1]),color:s[2],materialId:s[3]??"default"},api.hits,false,target?.id);
  };
  const disabled=!target&&!api.hits.length;
  const list=(items:readonly Swatch[],labels:boolean)=><div style={{display:"grid",gap:4,gridTemplateColumns:labels?"1fr 1fr":"repeat(7,1fr)"}}>
    {items.map(s=><button key={s[2]} type="button" disabled={disabled} title={tr(s[0],s[1])} aria-label={tr(s[0],s[1])}
      onClick={()=>apply(s)} style={{display:"flex",alignItems:"center",gap:5,textAlign:"left",fontSize:12,minWidth:0,padding:labels?4:0,
      background:labels?"transparent":s[2],color:"inherit",height:labels?36:25,border:active===s[2]?"2px solid #3498db":"1px solid #8886"}}>
      {labels&&<><span style={{flex:"0 0 23px",height:23,borderRadius:"50%",background:"radial-gradient(circle at 35% 25%,#fff9,transparent 45%,#0006),"+s[2]}}/>{tr(s[0],s[1])}</>}
    </button>)}
  </div>;
  return <section className="native-finishes" style={{display:"grid",gap:8,fontSize:12}}>
    <b>{tr("Materials","材质")} · {target?.name??api.selected?.name??(disabled?tr("Select objects or faces","请选择对象或子面"):api.hits.length)}</b>
    <select style={{color:"#19202b",background:"#edf1f5",height:27}} value={target?.id??""} onChange={e=>setLayer(e.target.value)}>
      <option value="">{tr("Apply to selection","赋给选中对象或子面")}</option>
      {layers.map(l=><option key={l.id} value={l.id}>{tr("Layer","图层")} · {l.name}</option>)}
    </select>
    {list(finishes,true)}
    <b>{tr("Colors","颜色")}</b>{list(colors,false)}
    <button disabled={disabled} onClick={()=>api.paint(null,api.hits,false,target?.id)}>{target?tr("Reset layer","重置图层材质"):api.hits.some(t=>t.face)?tr("Inherit object","继承对象材质"):tr("By layer","按图层")}</button>
    {!target&&<button disabled={disabled} onClick={api.tray.onClearFaces}>{tr("Clear face overrides","清除单面覆盖")}</button>}
    <SkyControls zh={zh}/><button onClick={render}>{tr("Rendered view","切换到渲染模式")}</button>
  </section>;
}
