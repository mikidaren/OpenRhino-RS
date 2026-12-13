import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CurveData, InteractiveSessionState, TriMeshData } from "../types/blueprint";
import type { Pt } from "../core/geometry/math";
import type { SubDCage } from "../core/geometry/subd";
import type { revolveSubD } from "../core/geometry/revolveSubD";
import { cplaneZAxis, type CPlaneState } from "../viewport/cplane";

type Fields = { points:Pt[]; angle:string; startAngle:string; segmentCount:string };
type Adapter = {
  profile:CurveData; current:()=>boolean; normal:()=>CPlaneState;
  build:typeof revolveSubD; mesh:(c:SubDCage,id:string)=>TriMeshData;
  commit:(c:SubDCage)=>void; previewId:string;
};
type Session = Fields & { api:Adapter };
const numeric = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i;
function number(raw:string) {
  if (!numeric.test(raw.trim()) || !Number.isFinite(Number(raw))) throw Error("请输入有效数值 / Invalid number");
  return Number(raw);
}
function point(raw:string):Pt {
  const xyz=raw.split(",");
  if (xyz.length!==3) throw Error("坐标格式 / Expected x,y,z");
  return xyz.map(number) as Pt;
}
const offset = (p:Pt,d:Pt):Pt => [p[0]+d[0],p[1]+d[1],p[2]+d[2]];

/** Do not infer a SubD axis from the legacy Surface defaults in the catalog. */
export function revolveFields(raw:string):Fields {
  const options=new Map<string,string>();
  for (const token of raw.trim().replace(/\s*=\s*/g,"=").split(/\s+/)) {
    const [key,value,...rest]=token.split("=");
    const k=key.toLowerCase();
    if (!["output","axisstart","axisend","center","axis","angle","startangle","segmentcount","fullcircle"].includes(k)
      || options.has(k) || !value || rest.length) throw Error("Unsupported or duplicate Revolve option: "+key);
    options.set(k,value);
  }
  if (options.get("output")?.toLowerCase()!=="subd") throw Error("Expected Output=SubD");
  const points:Pt[]=[];
  if (options.has("axis") || options.has("center")) {
    if (options.has("axisstart") || options.has("axisend") || !options.has("center") || !options.has("axis"))
      throw Error("Use AxisStart + AxisEnd, or Center + Axis");
    const p=point(options.get("center")!);
    points.push(p,offset(p,point(options.get("axis")!)));
  } else {
    if (options.has("axisstart")) points.push(point(options.get("axisstart")!));
    if (options.has("axisend")) {
      if (!points.length) throw Error("Specify AxisStart before AxisEnd");
      points.push(point(options.get("axisend")!));
    }
  }
  const full=options.get("fullcircle")?.toLowerCase();
  if (full && !["yes","true","1","no","false","0"].includes(full)) throw Error("FullCircle=Yes/No");
  const angle=options.get("angle")??"360";
  if (["yes","true","1"].includes(full??"") && number(angle)!==360) throw Error("FullCircle conflicts with Angle");
  return {points,angle,startAngle:options.get("startangle")??"0",segmentCount:options.get("segmentcount")??"12"};
}

export function useRevolveSubD(zh:boolean) {
  const [job,set]=useState<Session|null>(null);
  const live=useRef<Session|null>(null);
  const update=useCallback((s:Session|null)=>{live.current=s;set(s);},[]);
  const cancel=useCallback(()=>{if(live.current) update(null);},[update]);
  const begin=useCallback((fields:Fields,api:Adapter)=>update({...fields,api}),[update]);
  const pick=useCallback((p:Pt)=>{
    const s=live.current;
    if (s && s.points.length<2) update({...s,points:[...s.points,[...p]]});
  },[update]);
  const preview=useMemo(()=>{
    if (!job || job.points.length!==2) return null;
    const {api,points}=job;
    try {
      const cage=api.build(api.profile,{axisStart:points[0],axisEnd:points[1],angle:number(job.angle),
        startAngle:number(job.startAngle),segmentCount:number(job.segmentCount)});
      return {cage,mesh:api.mesh(cage,api.previewId)};
    } catch(e) { return {error:e instanceof Error ? e.message : String(e)}; }
  },[job]);
  const advance=()=>{
    if (!job || live.current!==job) return;
    if (job.points.length===1) {
      pick(offset(job.points[0],cplaneZAxis(job.api.normal())));
    } else if (preview?.cage) {
      cancel();
      if (job.api.current()) job.api.commit(preview.cage);
    }
  };
  useEffect(()=>{
    if (!job) return;
    const key=(e:KeyboardEvent)=>{
      if (e.isComposing || (e.key!=="Escape" && e.key!=="Enter")) return;
      if (e.key==="Enter" && (e.target as HTMLElement)?.closest?.("button")) return;
      e.preventDefault(); e.stopImmediatePropagation();
      if (e.key==="Escape") cancel(); else if (!e.repeat) advance();
    };
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  });
  const t=(cn:string,en:string)=>zh?cn:en;
  const session:InteractiveSessionState|null=job && job.points.length<2 ? {
    commandName:"Revolve", stepIndex:job.points.length, options:{}, selectedTargetIds:[],
    pickedPoints:job.points, pickConstraint:{kind:"cplane"}, canFinishWithEnter:job.points.length===1,
    prompt:job.points.length?t("点选轴终点，或按 Enter 使用构造平面 Z 轴","Pick axis end or Enter for CPlane Z")
      :t("点选旋转轴起点","Pick axis start"),
  } : null;
  const panel=job && <section aria-label="Revolve SubD" style={{position:"absolute",top:42,right:12,zIndex:32,
      width:282,maxWidth:"95%",maxHeight:"78%",overflow:"auto",padding:12,borderRadius:8,lineHeight:1.9,
      background:"var(--panel, #242932)",color:"var(--text, #eee)",fontSize:13}}>
    <strong>Revolve · SubD</strong>
    <div>{session?.prompt ?? t("预览","Preview")}</div>
    {job.points.map((p,i)=><div key={i}>{i?"B":"A"}: {p.map(x=>Number(x.toPrecision(6))).join(", ")}</div>)}
    {(["startAngle","angle","segmentCount"] as const).map((k,i)=><div key={k}><label>
      {[t("起角","Start angle"),t("扫角","Sweep"),t("分段","Segment count")][i]}{" "}
      <input type="number" step={k==="segmentCount"?1:"any"} style={{width:95}} value={job[k]}
        onChange={e=>update({...job,[k]:e.target.value})}/>
    </label></div>)}
    {preview?.error && <div role="alert">{preview.error}</div>}
    <button disabled={!preview?.cage && job.points.length!==1} onClick={advance}>
      {job.points.length===1?"CPlane Z":t("确认","Confirm")} ↵</button>
    <button onClick={()=>update({...job,points:[]})}>{t("重选轴","Repick axis")}</button>
    <button onClick={cancel}>{t("取消","Cancel")} Esc</button>
  </section>;
  return {active:!!job,panel,session,mesh:preview?.mesh,begin,cancel,pick,advance};
}
