import "./loftSubDPanel.css";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import { beginLoftSubD, reduceLoftSubD as step, type LoftAction, type LoftSession } from "./loftSubDWorkflow";
import { closingProfileIssue, loftCage, loftPoints, loftFaceCount, MAX_LOFT_FACES } from "./loftSubDGeometry";

type Job = {
  session: LoftSession;
  mesh: (c: SubDCage, id: string) => TriMeshData;
  commit: (c: SubDCage) => void;
  previewId: string;
  message?: string;
};
function pick(job: Job, ids: string[], curves: CurveData[], mode: string): Job {
  let session = job.session;
  let message = "";
  if (session.stage !== "select") return job;
  for (const id of ids) {
    const exists = session.draft.sections.some(s => s.id === id);
    if (mode === "remove" || (mode === "toggle" && exists)) {
      session = step(session, { type:"remove", id });
      continue;
    }
    if (exists) continue;
    const curve = curves.find(c => c.id === id);
    if (!curve) continue;
    const points = loftPoints(curve);
    if (points.length < (curve.closed ? 3 : 2) || points.some(p => !p.every(Number.isFinite))) {
      message = "无效截线 / Invalid profile";
      continue;
    }
    const next = step(session, { type:"pick", profile:{ id, closed:curve.closed,
      knots: curve.closed ? points.map((_,i) => i/points.length) : undefined } });
    if (next === session) message = "不能混选开闭截线 / Mixed open and closed profiles";
    session = next;
  }
  return { ...job, session, message };
}

export function useLoftSubD(curves: CurveData[], zh: boolean) {
  const [job, set] = useState<Job | null>(null);
  const live = useRef<Job | null>(null);
  const update = useCallback((next: Job | null) => { live.current = next; set(next); }, []);
  const begin = useCallback((ids: string[], source: CurveData[], mesh: Job["mesh"], commit: Job["commit"], previewId: string) => {
    update(pick({ session:beginLoftSubD(), mesh, commit, previewId }, ids, source, "add"));
  }, [update]);
  const cancel = useCallback(() => { if (live.current) update(null); }, [update]);
  const select = (ids: string[], mode: string) => {
    const current = live.current;
    if (current?.session.stage === "select") update(pick(current, ids, curves, mode));
  };
  const preview = useMemo(() => {
    if (!job || !["seams","preview"].includes(job.session.stage)) return null;
    const cage = loftCage(job.session.draft, curves);
    if (!cage) return null;
    const mesh = job.mesh(cage, job.previewId);
    return { cage, mesh };
  }, [curves, job]);
  const send = (action: LoftAction) => {
    if (!job || live.current !== job) return;
    let session = job.session;
    if (action.type === "enter" && session.stage === "preview" && preview)
      session = step(session, { type:"rendered", draft:session.draft });
    session = step(session, action);
    if (session.stage === "confirmed" && preview) {
      cancel();
      job.commit(preview.cage);
    } else if (session !== job.session) update({ ...job, session, message:"" });
  };
  useEffect(() => {
    if (!job) return;
    const keyboard = (e: KeyboardEvent) => {
      if (e.isComposing || (e.key !== "Escape" && e.key !== "Enter")) return;
      if (e.key === "Enter" && (e.target as HTMLElement)?.closest?.("button,select")) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape") cancel();
      else if (!e.repeat) send({ type:"enter" });
    };
    window.addEventListener("keydown", keyboard, true);
    return () => window.removeEventListener("keydown", keyboard, true);
  });
  const t = (cn:string,en:string) => zh ? cn : en;
  const stage = job?.session.stage;
  const sections = job?.session.draft.sections ?? [];
  const opts = job?.session.draft.options;
  const faces = job ? loftFaceCount(job.session.draft, curves) : 0;
  const issue = useMemo(() => job && stage==="preview" && !preview && faces<=MAX_LOFT_FACES
    ? closingProfileIssue(job.session.draft,curves) : null, [job,stage,preview,faces,curves]);
  const panel = job && opts && (
    <section className="loft-subd-panel" aria-label="LoftSubD" style={{ position:"absolute", right:12, top:42, zIndex:30, padding:12,
      width:300, maxWidth:"95%", maxHeight:"75%", overflow:"auto", borderRadius:8, background:"var(--panel, #242932)",
      color:"var(--text, #eee)", boxShadow:"0 4px 16px #0004", fontSize:13, lineHeight:1.9 }}>
      <strong>LoftSubD · {stage === "select" ? t("按顺序点选截线","Pick profiles in order") :
        stage === "seams" ? t("调整接缝","Align seams") : t("预览","Preview")}</strong>
      {preview && <div className="loft-subd-note">{t("预览不会保存，请先确认。","Confirm to include this preview in Save.")}</div>}
      {sections.map((s,i) => <div key={s.id}>
        {i+1}. {curves.find(c=>c.id===s.id)?.name || s.id}{" "}
        <button onClick={()=>send({type:"flip",id:s.id})}>{s.flipped ? "←" : "→"} {t("翻转","Flip")}</button>
        {stage === "select" && <button onClick={()=>send({type:"remove",id:s.id})}>×</button>}
        {stage === "seams" && <label>{t("接缝","Seam")} {Math.round(s.seam*(s.knots?.length ?? 0))+1}
          <input type="range" min={0} max={(s.knots?.length ?? 1)-1} step={1}
            value={Math.round(s.seam*(s.knots?.length ?? 0))}
            onChange={e=>send({type:"seam",id:s.id,parameter:Number(e.target.value)/(s.knots?.length ?? 1)})}/>
        </label>}
      </div>)}
      {stage === "seams" && <button onClick={()=>send({type:"natural"})}>{t("重置接缝","Natural")}</button>}
      {stage === "preview" && <div>
        <label><input type="checkbox" disabled={sections.length<3} checked={opts.closed}
          onChange={e=>send({type:"options",patch:{closed:e.target.checked}})}/>{t("沿放样方向闭合","Closed loft")}</label><br/>
        <label>{t("截线间分段","Divisions")} <input style={{width:65}} type="number" min={1} max={128} value={opts.divisions}
          onChange={e=>send({type:"options",patch:{divisions:Math.min(128,Number(e.target.value))}})}/></label><br/>
        <label><input type="checkbox" checked={opts.shapeSegments!==null}
          onChange={e=>send({type:"options",patch:{shapeSegments:e.target.checked ? 12 : null}})}/>
          {t("重采样截线","Resample profiles")}</label>
        {opts.shapeSegments!==null && <input style={{width:65}} type="number" min={sections[0].closed ? 3 : 1}
          max={512} value={opts.shapeSegments}
          onChange={e=>send({type:"options",patch:{shapeSegments:Math.min(512,Number(e.target.value))}})}/>}
      </div>}
      {job.message && <div role="alert">{job.message}</div>}
      {stage === "preview" && !preview && <div role="alert">{faces > MAX_LOFT_FACES
        ? t(`控制面 ${faces}，上限 ${MAX_LOFT_FACES}。请减少分段。`, `${faces} control faces exceed ${MAX_LOFT_FACES}. Reduce segments or divisions.`)
        : issue==="complex" ? t("重复点过多，请简化截线。","Too many repeated points. Simplify the profiles.")
        : issue==="duplicate"
        ? t("沿放样方向闭合会自动接回首截线。请按 Esc 重选，去掉重复末截线。","Closed loft already joins the first profile. Press Esc and reselect without the duplicate final profile.")
        : sections[0]?.closed
        ? t("返回调缝，对齐各截线起点；方向相反时点「翻转」。点数不同时可重采样。", "Back to seams: match the start points. Use Flip for opposite directions. Resample unequal profiles.")
        : t("连线交叉时请检查方向，点「翻转」调整截线。检查退化线；点数不同时可重采样。","For crossed connections, check direction and use Flip. Check for degenerate profiles; resample unequal counts.")}</div>}
      {stage === "preview" && sections[0]?.closed &&
        <button type="button" onClick={()=>send({type:"backToSeams"})}>{t("返回调缝","Back to seams")}</button>}
      <button className="loft-subd-primary" disabled={sections.length<2 || (stage==="preview" && !preview)}
        onClick={()=>send({type:"enter"})}>{stage==="preview" ? t("确认","Confirm") : t("下一步","Next")} ↵</button>
      <button onClick={cancel}>{t("取消","Cancel")} Esc</button>
    </section>
  );
  return { begin, cancel, active:!!job, select, ids:sections.map(s=>s.id), panel, mesh:preview?.mesh };
}
