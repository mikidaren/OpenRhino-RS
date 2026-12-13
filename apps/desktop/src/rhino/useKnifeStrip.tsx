import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { SubDCage, subdCageToMesh } from "../core/geometry/subd";
import type { knifeSubDStrip } from "../core/geometry/subdKnifeStrip";
import type { SubObjectSelection as Pick, TriMeshData } from "../types/blueprint";
import { emptyStrip, extendStrip } from "./knifeStripSession";

type Adapter = {
  id:string;
  source:SubDCage;
  resolve:()=>SubDCage | undefined;
  render:typeof subdCageToMesh;
  knife:typeof knifeSubDStrip;
  commit:(cage:SubDCage)=>void;
};
type Job = Adapter & {
  box:SubDCage; mesh:TriMeshData;
  strip:ReturnType<typeof emptyStrip>;
  picks:Pick[];
  reviewing:boolean;
  error?:string;
};

export function useKnifeStrip(scene:TriMeshData[], cages:ReadonlyMap<string,SubDCage>, zh:boolean) {
  const [job,setJob]=useState<Job|null>(null);
  const live=useRef<Job|null>(null);
  const update=useCallback((next:Job|null)=>{ live.current=next;setJob(next); },[]);
  const cancel=useCallback(()=>{if(live.current) update(null);},[update]);
  const begin=useCallback((api:Adapter)=>{
    const box={...api.source,smooth:false};
    update({...api,box,mesh:api.render(box,api.id),strip:emptyStrip(),picks:[],reviewing:false});
  },[update]);
  const select=useCallback((p:Pick|null)=>{
    const j=live.current;
    if (!j || j.reviewing) return;
    if (j.source!==j.resolve()) return cancel();
    try {
      const strip=extendStrip(j.id,j.source,j.strip,p,j.knife);
      update({...j,strip,picks:[...j.picks,p!],error:undefined});
    } catch(err) { update({...j,error:err instanceof Error?err.message:String(err)}); }
  },[update,cancel]);
  const back=useCallback(()=>{
    const j=live.current;
    if (!j) return;
    if (j.source!==j.resolve()) return cancel();
    const picks=j.reviewing?j.picks:j.picks.slice(0,-1);
    const hits=j.strip.hits.slice(0,picks.length),faces=j.strip.faces.slice(0,Math.max(0,picks.length-1));
    const result=faces.length?j.knife(j.source,faces,hits):undefined;
    const box={...j.source,smooth:false};
    update({...j,picks,strip:{hits,faces,cut:result?.ok?result:undefined},
      box,mesh:j.render(box,j.id),reviewing:false,error:undefined});
  },[update,cancel]);
  const advance=useCallback(()=>{
    const j=live.current;
    if (!j?.strip.cut || j.error) return;
    if (j.source!==j.resolve()) return cancel();
    if (j.reviewing) {
      cancel();
      j.commit(j.strip.cut.cage);
      return;
    }
    const box={...j.strip.cut.cage,smooth:false};
    update({...j,reviewing:true,box,mesh:j.render(box,j.id)});
  },[cancel,update]);
  useEffect(()=>{
    if (!job) return;
    if (job.source!==job.resolve()) {cancel(); return;}
    const key=(e:KeyboardEvent)=>{
      if(e.isComposing || e.keyCode===229) return;
      const target=e.target as HTMLElement|null;
      const typing=target instanceof HTMLInputElement && target.value.trim();
      if(e.key!=="Escape" && (typing || target?.closest?.("button,select,textarea,[contenteditable=true]"))) return;
      if(!["Escape","Enter","Backspace"].includes(e.key)) return;
      e.preventDefault();e.stopImmediatePropagation();
      if(e.repeat) return;
      if(e.key==="Escape") cancel();
      else if(e.key==="Backspace") back();
      else advance();
    };
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  },[job,scene,cages,advance,cancel,back]);
  const preview=useMemo(()=>job?scene.map(m=>m.id===job.id?{...m,...job.mesh}:m):null,[scene,job]);
  const boxCages=useMemo(()=>job?new Map(cages).set(job.id,job.box):cages,[cages,job]);
  const marks=useMemo(()=>{
    if(!job) return [];
    const points=job.strip.hits.map(({edge:[a,b],t})=>{
      const p=job.source.vertices[a]!,q=job.source.vertices[b]!;
      return p.map((x,i)=>x*(1-t)+q[i]!*t) as [number,number,number];
    });
    const picks:Pick[]=job.picks.map((p,i)=>({...p,kind:"vertex",controlPath:[points[i]!]}));
    if(points.length>1) picks.push({...job.picks[0]!,kind:"edge",controlPath:points});
    return picks;
  },[job]);
  const t=(cn:string,en:string)=>zh?cn:en;
  const panel=job && <section aria-label="Knife strip" style={{position:"absolute",top:44,right:12,zIndex:32,
    width:260,maxWidth:"90%",padding:12,borderRadius:8,background:"var(--bg-2)",color:"var(--text-1)",fontSize:13,lineHeight:1.7}}>
    <strong>Knife · {t("四边面带","Quad strip")} · {job.strip.faces.length} {t("面","faces")}</strong>
    <div>{job.reviewing?t("已预览，两侧均保留。","Preview · both sides retained."):
      t("逐点点击控制边，每个面从一边切到对边。不穿透背面。","Click each crossing on opposite box edges. No through-cut.")}</div>
    {job.error && <div role="alert">{job.error}</div>}
    <button onClick={back} disabled={!job.picks.length}>{job.reviewing?t("返回","Back"):t("撤回一点","Undo point")}</button>
    <button onClick={advance} disabled={!job.strip.cut || !!job.error}>{job.reviewing?t("应用","Apply"):t("预览","Preview")} ↵</button>
    <button onClick={cancel}>{t("取消","Cancel")} Esc</button>
  </section>;
  return {begin,cancel,select,advance,active:!!job,panel,marks,preview,boxCages};
}
