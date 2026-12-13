import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatMeasurement, type MeasurementUnit } from "../core/measurement";
import type { SubObjectSelection as Pick, TriMeshData } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import type { matchSubDEdges, MatchSubDEdgeOptions, MatchSubDEdgeResult } from "../core/geometry/matchSubDEdges";

type Selection = { id:string; cage:SubDCage; picks:Pick[] };
type Adapter = {
  resolve: (id:string) => SubDCage | undefined;
  match: typeof matchSubDEdges;
  render: (cage:SubDCage,id:string) => TriMeshData;
  commit: (id:string,cage:SubDCage) => void;
};
type Job = {
  api: Adapter;
  source?: Selection;
  target?: Selection;
  phase: "source" | "target" | "preview";
  options: MatchSubDEdgeOptions;
  result?: MatchSubDEdgeResult;
  mesh?: TriMeshData;
  error?: string;
};
function edge(p:Pick) {
  if (p.controlComponent?.kind !== "edge") throw Error("请选择细分控制边 / Select an authored edge");
  return p.controlComponent.vertices;
}
function fresh(job:Job) {
  return [job.source,job.target].every(s => !s || job.api.resolve(s.id) === s.cage);
}
export function matchPick(job:Job, pick:Pick|null, subtract=false): Job {
  if (job.phase === "preview" || !pick) return job;
  const phase = job.phase, prev = job[phase];
  const id = pick.meshId;
  const cage = job.api.resolve(id);
  const fail = (error:string) => ({ ...job,error });
  if (!cage || !fresh(job)) return fail("对象已变化或不可编辑 / Object changed or unavailable");
  if ((phase==="target" && id===job.source?.id) || (prev && prev.id !== id))
    return fail("每组只选一个对象，两组对象须不同 / Pick one distinct object per chain");
  if (pick.controlComponent?.kind !== "edge") return fail("请选择细分控制边 / Select a SubD control edge");
  const [a,b] = edge(pick);
  const prior = prev?.picks ?? [];
  const same = (p:Pick) => edge(p).includes(a) && edge(p).includes(b);
  if (subtract) {
    const picks = prior.filter(p=>!same(p));
    return { ...job, [phase]:picks.length ? {id,cage,picks} : undefined, error:undefined };
  }
  if (prior.some(same)) return job;
  let uses=0;
  for (const face of cage.faces) {
    const i=face.indexOf(a);
    if (i>=0 && (face[(i+1)%face.length]===b || face[(i+face.length-1)%face.length]===b)) uses++;
  }
  if (uses !== 1) return fail("只支持裸边，不支持内部边 / Select a naked boundary edge");
  if (prior.length && !edge(prior[prior.length-1]).some(v=>v===a || v===b))
    return fail("按相邻顺序选择 / Pick the next connected edge");
  return { ...job, [phase]:{ id,cage,picks:[...prior,pick] }, error:undefined };
}

export function matchNext(job:Job, options=job.options):Job {
  if (!fresh(job)) return { ...job, result:undefined, mesh:undefined, error:"对象已变化，请取消 / Stale objects; cancel" };
  if (job.phase === "source") return job.source ? { ...job, phase:"target", error:undefined } : job;
  const { source:a, target:b, api } = job;
  if (!a || !b) return job;
  try {
    const result = api.match(a.cage,a.picks.map(edge),b.cage,b.picks.map(edge),options);
    const mesh = api.render(result.cage,a.id);
    return { ...job,phase:"preview",options,result,mesh,error:undefined };
  } catch (err) {
    return { ...job,options,result:undefined,mesh:undefined,error:err instanceof Error ? err.message : String(err) };
  }
}

export function useMatchSubD(scene:TriMeshData[],zh:boolean,units:MeasurementUnit) {
  const [job,set] = useState<Job|null>(null);
  const current = useRef<Job|null>(null);
  const update = useCallback((j:Job|null) => { current.current=j; set(j); },[]);
  const cancel = useCallback(()=>{ if (current.current) update(null); },[update]);
  const begin = useCallback((api:Adapter, preselected:Pick[])=>{
    let draft:Job={api,phase:"source",options:{direction:"auto",seam:"asPicked"}};
    for (const pick of preselected) {
      draft=matchPick(draft,pick);
      if (draft.error) { draft={ ...draft,source:undefined }; break; }
    }
    update(draft);
  },[update]);
  const select = useCallback((p:Pick|null,subtract=false)=>{
    if (current.current) update(matchPick(current.current,p,subtract));
  },[update]);
  const advance = useCallback(()=>{
    const j=current.current;
    if (!j) return;
    if (j.phase !== "preview" || !j.result || !j.source || !fresh(j)) {
      update(matchNext(j)); return;
    }
    cancel();
    j.api.commit(j.source.id,j.result.cage);
  },[cancel,update]);
  useEffect(()=>{
    if (!job) return;
    const key=(e:KeyboardEvent)=>{
      if (e.isComposing || (e.key!=="Escape" && e.key!=="Enter")) return;
      if (e.key==="Enter" && (e.target as HTMLElement)?.closest?.("button,select")) return;
      e.preventDefault(); e.stopImmediatePropagation();
      if (e.key==="Escape") cancel();
      else if (!e.repeat) advance();
    };
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  },[job,advance,cancel]);
  const preview = useMemo(()=>job?.mesh && fresh(job)
    ? scene.map(m=>m.id===job.source?.id ? job.mesh! : m) : null,[job,scene]);
  const t=(cn:string,en:string)=>zh?cn:en;
  const phase=job?.phase;
  const picks=phase==="source" ? job?.source?.picks : job?.target?.picks;
  const sample=job?.result?.sample;
  const panel=job && <section aria-label="MatchSubD" style={{position:"absolute",top:44,right:12,zIndex:32,
    width:305,maxWidth:"92%",maxHeight:"74%",overflow:"auto",padding:12,borderRadius:8,fontSize:13,
    background:"var(--panel, #242932)",color:"var(--text, #eee)",lineHeight:1.8}}>
    <strong>MatchSubD · {phase==="source" ? t("选择待调整的裸边","Source boundary")
      : phase==="target" ? t("选择目标裸边","Target boundary") : t("控制点位置预览","Control position preview")}</strong>
    {phase!=="preview" && <div>{t("依次点选相邻裸边，Alt 单击移除。","Pick adjacent naked edges in order. Alt-click removes.")}</div>}
    {[job.source,job.target].map((chain,i)=>chain && <div key={i}>
      {i===0?t("源","Source"):t("目标","Target")} · {chain.cage.name} · {chain.picks.map(p=>edge(p).join("–")).join(", ")}
    </div>)}
    {phase!=="source" && <>
      <label>{t("方向","Direction")} <select value={job.options.direction} onChange={e=>{
        const options={...job.options,direction:e.target.value as MatchSubDEdgeOptions["direction"]};
        update(phase==="preview" ? matchNext(job,options) : {...job,options});
      }}>
        <option value="auto">{t("自动","Auto")}</option><option value="asPicked">{t("按选取顺序","As picked")}</option>
        <option value="reverse">{t("反向","Reverse")}</option>
      </select></label>
      {job.result?.closed && <label><input type="checkbox" checked={job.options.seam==="nearestVertex"}
        onChange={e=>update(matchNext(job,{...job.options,seam:e.target.checked?"nearestVertex":"asPicked"}))}/>
        {t("最近控制点接缝","Nearest seam vertex")}</label>}
    </>}
    {phase==="preview" && job.result && <div>{t("仅匹配控制点位置。","Control positions only. ")}
      {sample ? t(`细分 ${sample.level} 级采样最大间隙：${formatMeasurement(sample.maxGap, 1, units)}`,
        `Level ${sample.level} max sampled gap: ${formatMeasurement(sample.maxGap, 1, units)}`) : t("未测量平滑间隙","Smooth gap not measured")}</div>}
    {job.error && <div role="alert">{job.error}</div>}
    <button disabled={!picks?.length || (phase==="preview" && !preview)}
      onClick={advance}>{phase==="preview"?t("确认","Confirm"):t("下一步","Next")} ↵</button>
    <button onClick={()=>update({api:job.api,phase:"source",options:{direction:"auto",seam:"asPicked"}})}>{t("重选","Restart")}</button>
    <button onClick={cancel}>{t("取消","Cancel")} Esc</button>
  </section>;
  return { active:!!job, begin,cancel,advance,select,picks,preview,panel };
}
