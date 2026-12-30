import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { EngineeringTabProps } from "./engineeringTypes";
import { makeEngineeringStageBridge, type Manifest, type Profession } from "./stageBridge";
import {
  PROFESSIONS, decodeAnchorInput, decodeBrief, decodeManifest, guardPin, intervalText,
  isOwnedId, isSha, manifestKey, pin, samePin, targetText, requestProgramReport,
  requestProgramBriefSet, requestBaseline, requestInspection, highlightNativeRoots,
  type Anchor, type AnchorStatus, type Baseline, type Inspection, type ProgramBrief, type ProgramReport,
  type ScopePin,
} from "./programProfession";

export type ProgramProfessionProps=EngineeringTabProps & {tab:"program"|"professions";visible?:boolean};
type Pinned<T>={pin:ScopePin;value:T};
type Message={kind:"success"|"error";text:string};
const names:Record<Profession,[string,string]>={planning:["Planning","规划"],architecture:["Architecture","建筑"],landscape:["Landscape","景观"],construction:["Construction","施工"]};
const metricNames={floorAreaM2:["Floor area","楼面面积"],volumeM3:["Volume","体积"],heightM:["Height","高度"],far:["FAR","容积率"],count:["Count","数量"]} as const;
const statusNames={pass:["Pass","达标"],fail:["Fail","未达标"],unverified:["Unverified","待核验"],unlanded:["Unlanded","未落地"]} as const;
const messageText=(error:unknown)=>error instanceof Error?error.message:String(error);

export function ProgramProfessionTabs(props:ProgramProfessionProps){
  // Preserve unsaved brief input across tab switches. Another engineering
  // tab may change lineage/brief metadata without incrementing geometry
  // revision, so the quantity receipt is explicitly refreshed on return.
  return <><div hidden={props.tab!=="program"}><ProgramTab {...props} active={props.visible!==false&&props.tab==="program"}/></div>
    <div hidden={props.tab!=="professions"}><ProfessionTab {...props}/></div></>;
}
function useOperation(){
  const held=useRef(false);const [busy,setBusy]=useState(false);const [message,setMessage]=useState<Message>();
  const run=async(work:()=>Promise<void>)=>{
    if(held.current)return;
    held.current=true;setBusy(true);setMessage(undefined);
    try{await work();}catch(e){setMessage({kind:"error",text:messageText(e)});}
    finally{held.current=false;setBusy(false);}
  };
  return {busy,message,run,setMessage};
}
function Notice({message}:{message?:Message}){
  return message?<p className={"engineering-status engineering-status--"+message.kind} role={message.kind==="error"?"alert":"status"}>{message.text}</p>:null;
}
function ProgramTab(props:ProgramProfessionProps&{active:boolean}){
  const zh=props.language==="zh-CN", t=(en:string,cn:string)=>zh?cn:en, call=props.invoke??invoke, op=useOperation();
  const scope=props.current(),stage=scope?.bridge?.getStage();
  const [report,setReport]=useState<Pinned<ProgramReport>>();
  const [draft,setDraft]=useState("");
  const [lastBrief,setLastBrief]=useState<Pinned<{brief:ProgramBrief;briefSha256:string}>>();
  const [priorDigest,setPriorDigest]=useState("");
  const fresh=report&&samePin(report.pin,scope);
  const localBrief=lastBrief&&lastBrief.pin.documentId===scope?.documentId?lastBrief.value:undefined;
  // Staged authoritative brief includes exact previous digest, ordinary
  // managed documents may only have a report. Never infer a digest from it.
  const stageBrief=stage?.documentId===scope?.documentId?stage?.programBrief:undefined;
  const stageDigest=stage&&stage.documentId===scope?.documentId&&isSha(stage.programBriefSha256)?stage.programBriefSha256:undefined;
  const knownDigest=stageDigest??localBrief?.briefSha256;
  useEffect(()=>{
    setDraft(stageBrief?JSON.stringify(stageBrief,null,2):"");setPriorDigest("");
    setReport(undefined);setLastBrief(undefined);
  // Switching document, not every modeling revision, resets unsaved JSON draft.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  },[scope?.documentId]);
  useEffect(()=>{if(!props.active)setReport(undefined);},[props.active]);
  const refresh=async()=>{
    const result=await requestProgramReport(props.current,call);
    setReport(result);
  };
  const attach=async()=>{
    const expected=pin(props.current(),true);
    const brief=decodeBrief(JSON.parse(draft));
    const known=knownDigest??(isSha(priorDigest.trim())?priorDigest.trim():undefined);
    // If an existing native report is visible, never attempt replacement
    // by pretending no existing brief. An explicit known digest is required.
    if(fresh&&!known)throw Error(t("Existing brief requires its native SHA-256 to replace.","替换现有任务书须提供实际原生 SHA-256。"));
    if(priorDigest.trim()&&!knownDigest&&!isSha(priorDigest.trim()))throw Error(t("Invalid prior native brief SHA-256.","现有任务书 SHA-256 格式错误。"));
    const receipt=await requestProgramBriefSet(props.current,call,expected,brief,known);
    const currentBridge=props.current()?.bridge;
    currentBridge?.updateProgram(expected.documentId,receipt.brief,receipt.briefSha256,receipt.professionManifest);
    if(receipt.professionManifest)props.onManifest(receipt.professionManifest,
      props.manifest&&manifestKey(props.manifest)===manifestKey(receipt.professionManifest)?props.manifestSha256:undefined);
    setLastBrief({pin:expected,value:{brief:receipt.brief,briefSha256:receipt.briefSha256}});
    setDraft(JSON.stringify(receipt.brief,null,2));setReport(undefined);
    op.setMessage({kind:"success",text:t("Native brief saved. Refresh the actual quantity report.","原生任务书已保存，可刷新实际算量报告。")});
    // Read back actual project quantities, not local targets. If this read
    // fails, saved receipt still remains visible and native authority intact.
    try{await refresh();}catch(e){
      op.setMessage({kind:"error",text:t("Brief saved, but report refresh failed: ","任务书已保存，但报告刷新失败：")+messageText(e)});
    }
  };
  const highlight=async(ids:readonly string[])=>{
    if(!props.highlight||!fresh||!ids.length)throw Error(t("Current native highlight is unavailable.","当前原生高亮不可用。"));
    if(!await highlightNativeRoots(props.current,report!.pin,ids,props.highlight))throw Error(t("These roots cannot be highlighted by the current renderer (hidden, locked or unsupported instances).","当前视口无法高亮这些根实体（隐藏、锁定或不支持的实例）。"));
  };
  return <section className="engineering-tab engineering-program" aria-label={t("Program reconciliation","任务书核对")}>
    <h3>{t("Program reconciliation","任务书核对")}</h3>
    <p className="engineering-note">{scope?t("Native revision ","原生修订 ")+scope.revision:t("Open an owned native project first.","请先打开托管原生项目。")}</p>
    <div className="engineering-actions">
      <button type="button" disabled={!scope||op.busy} onClick={()=>void op.run(refresh)}>{t("Refresh native report","刷新原生报告")}</button>
      {knownDigest&&<span title={knownDigest} className="engineering-note">SHA {knownDigest.slice(0,12)}…</span>}
    </div>
    {report&&!fresh&&<p role="status" className="engineering-note">{t("Model revision changed. Refresh before using these quantities.","模型修订已变化，请刷新后再使用算量。")}</p>}
    {fresh&&<div className="engineering-report">
      <p><strong>{report.value.briefId}</strong> · {t("revision","修订")} {report.value.revision}</p>
      <div className="engineering-table-scroll"><table className="engineering-table">
        <thead><tr>{[t("Requirement","任务"),t("Metric","指标"),t("Target ± tolerance","目标 ± 容差"),t("Actual","实测"),t("Delta","偏差"),t("Status","状态"),t("Native roots","原生根实体")].map(h=><th key={h}>{h}</th>)}</tr></thead>
        <tbody>{report.value.rows.map(row=><tr key={row.requirementId}>
          <td>{row.label}<small>{row.requirementId}</small>{row.issues.length>0&&<ul className="engineering-list">{row.issues.map((issue,i)=><li key={i}>{issue}</li>)}</ul>}
            {row.sourceRefs.map((r,i)=><small key={i} title={r.sourceSha256}>{r.class} {r.globalId}</small>)}</td>
          <td>{metricNames[row.metric][zh?1:0]}</td>
          <td>{targetText(row.target,row.metric)}</td><td>{intervalText(row.measured,row.metric)}</td>
          <td>{intervalText(row.difference,row.metric)}</td>
          <td><span className={"engineering-chip engineering-chip--"+row.status}>{statusNames[row.status][zh?1:0]}</span></td>
          <td><details><summary>{row.rootIds.length}</summary><ul className="engineering-list">{row.rootIds.map(id=><li key={id}><code>{id}</code></li>)}</ul></details>
            <button type="button" disabled={!props.highlight||!row.rootIds.length||op.busy} onClick={()=>void op.run(()=>highlight(row.rootIds))}>{t("Highlight","高亮")}</button></td>
        </tr>)}</tbody></table></div>
      <details><summary>{t("Unlanded requirements","未落地要求")} ({report.value.unlandedRequirements.length})</summary><ul className="engineering-list">{report.value.unlandedRequirements.map(id=><li key={id}>{id}</li>)}</ul></details>
      <details><summary>{t("Unassigned native roots","未归属原生根实体")} ({report.value.unassignedNativeRoots.length})</summary><ul className="engineering-list">{report.value.unassignedNativeRoots.map(id=><li key={id}><code>{id}</code></li>)}</ul></details>
      <details><summary>{t("Unassigned IFC spaces","未归属 IFC 空间")} ({report.value.unassignedSpatial.length})</summary><ul className="engineering-list">{report.value.unassignedSpatial.map((r,i)=><li key={i} title={r.sourceSha256}>{r.class} {r.globalId}</li>)}</ul></details>
      <details><summary>{t("Unassigned program spaces","未归属任务空间")} ({report.value.unassignedSpaces.length})</summary><ul className="engineering-list">{report.value.unassignedSpaces.map(id=><li key={id}>{id}</li>)}</ul></details>
    </div>}
    <details className="engineering-editor"><summary>{t("Attach / replace task brief JSON","关联 / 替换任务书 JSON")}</summary>
      <p className="engineering-note">{t("Use explicit tomo.program-brief/1 definitions and real native IDs. The native host checks the prior SHA and recalculates measures.","使用明确的 tomo.program-brief/1 定义和真实原生 ID。原生宿主核验前一摘要并重新计算。")}</p>
      <div className="engineering-actions">
        <button type="button" disabled={!stageBrief&&!localBrief||op.busy} onClick={()=>setDraft(JSON.stringify(stageBrief??localBrief?.brief,null,2))}>{t("Load attached native brief","载入已关联原生任务书")}</button>
        <label>{t("Choose JSON","选择 JSON")} <input type="file" accept=".json,application/json" disabled={op.busy} onChange={e=>{
          const file=e.currentTarget.files?.[0];if(file)void op.run(async()=>{if(file.size>128*1024)throw Error(t("Task brief exceeds native 128 KiB budget.","任务书超过原生 128 KiB 预算。"));setDraft(JSON.stringify(decodeBrief(JSON.parse(await file.text())),null,2));});
        }}/></label>
      </div>
      <label className="engineering-field">{t("Task brief JSON","任务书 JSON")}<textarea rows={10} spellCheck={false} value={draft} onChange={e=>setDraft(e.target.value)} disabled={op.busy}/></label>
      {!knownDigest&&<label className="engineering-field">{t("Previous native brief SHA (if replacing)","现有原生任务书 SHA（替换时填写）")}<input value={priorDigest} onChange={e=>setPriorDigest(e.target.value)} spellCheck={false} disabled={op.busy}/></label>}
      <button type="button" disabled={!scope?.ready||!draft.trim()||op.busy} onClick={()=>void op.run(attach)}>{t("Save task brief natively","保存原生任务书")}</button>
    </details>
    <Notice message={op.message}/>
  </section>;
}

function ProfessionTab(props:ProgramProfessionProps){
  const zh=props.language==="zh-CN",t=(en:string,cn:string)=>zh?cn:en,call=props.invoke??invoke,op=useOperation();
  const scope=props.current(),stage=scope?.bridge?.getStage();
  const [bundleId,setBundleId]=useState(props.manifest?.bundleId??"");
  const [sourceIds,setSourceIds]=useState<Record<Profession,string>>({planning:"",architecture:"",landscape:"",construction:""});
  const [anchorJson,setAnchorJson]=useState("[]");
  const [profession,setProfession]=useState<Profession>("architecture");
  const [inspection,setInspection]=useState<Inspection>();
  const [baseline,setBaseline]=useState<Baseline>();
  const manifest=props.manifest??baseline?.manifest;
  const activeStage=stage&&manifest&&stage.manifest.bundleId===manifest.bundleId?stage:undefined;
  // If a native save advanced manifest generation, old read-only inspection
  // does not certify new bytes, even if its previously viewed project ID matches.
  const inspectionFresh=inspection&&manifest&&manifestKey(inspection.manifest)===manifestKey(manifest);
  const activeManifest=activeStage&&manifest&&manifestKey(activeStage.manifest)===manifestKey(manifest);
  const baselineFresh=baseline&&manifest&&manifestKey(baseline.manifest)===manifestKey(manifest);
  const manifestSha=props.manifestSha256??(baselineFresh?baseline.manifestSha256:undefined);
  useEffect(()=>{if(props.manifest?.bundleId)setBundleId(props.manifest.bundleId);},[props.manifest?.bundleId]);
  const readBaseline=async(id:string)=>{
    if(!isOwnedId(id))throw Error(t("Use an app-owned profession bundle UUID.","请使用应用托管专业工程 UUID。"));
    const result=await requestBaseline(id,call);
    setBaseline(result);props.onManifest(result.manifest,result.manifestSha256);setBundleId(id);
    return result;
  };
  const create=async()=>{
    const ids=Object.fromEntries(PROFESSIONS.map(p=>[p,sourceIds[p].trim()])) as Record<Profession,string>;
    if(!PROFESSIONS.every(p=>isOwnedId(ids[p]))||new Set(Object.values(ids)).size!==4)
      throw Error(t("Four distinct app-owned native project IDs are required.","需要四个不同的应用托管原生项目 ID。"));
    const anchors=decodeAnchorInput(anchorJson,ids);
    const returned=decodeManifest(await call("project_library_profession_create_v1",{sourceProjects:ids,anchors}));
    if(!returned.sections.every(s=>ids[s.profession]===s.projectId))throw Error(t("Created native bundle does not match selected source IDs.","已创建原生工程与所选源项目 ID 不符。"));
    setBundleId(returned.bundleId);props.onManifest(returned);setInspection(undefined);
    try{await readBaseline(returned.bundleId);}
    catch(e){op.setMessage({kind:"error",text:t("Bundle created; baseline hash not yet available: ","工程已创建，基线 SHA 尚未读取：")+messageText(e)});return;}
    op.setMessage({kind:"success",text:t("Four-profession native bundle created.","已创建四专业原生工程。")});
  };
  const inspect=async()=>{
    if(!manifest)throw Error(t("Read the pinned manifest first.","请先读取固定清单。"));
    const expected=manifest;
    const receipt=await requestInspection(expected,call);
    setInspection(receipt);op.setMessage({kind:"success",text:t("All four archive sections verified read-only; no editing stages opened.","四舱归档已只读核验；未额外打开编辑会话。")});
  };
  const open=async()=>{
    if(!manifest)throw Error(t("Read the pinned manifest first.","请先读取固定清单。"));
    if(!manifestSha)throw Error(t("Refresh the native manifest SHA before opening.","请先刷新原生清单 SHA。"));
    const source=makeEngineeringStageBridge({manifest,profession,mode:"working"},call);
    if(!await props.openStage(source))throw Error(t("Native stage was not adopted; previous model preserved.","原生会话未接管，保留原模型。"));
    const adopted=source.bridge.getStage(), now=props.current();
    if(!adopted||!now||now.bridge!==source.bridge||now.documentId!==adopted.documentId||adopted.profession!==profession)
      throw Error(t("Stage did not correlate with the actual current document.","编辑会话未与当前原生文档关联。"));
    props.onManifest(adopted.manifest,manifestKey(adopted.manifest)===manifestKey(manifest)?manifestSha:undefined);
    op.setMessage({kind:"success",text:t("Selected compartment opened. Other compartments remain unloaded.","已打开所选专业，其余专业保持未加载。")});
  };
  const save=async()=>{
    const expected=pin(props.current(),true), bridge=props.current()?.bridge;
    if(!bridge)throw Error(t("No selected native compartment.","未选择原生专业舱。"));
    const before=bridge.getStage();
    const saved=await props.saveStage(expected);
    guardPin(expected,props.current,true);
    const next=bridge.getStage();
    if(!before||!next||next.documentId!==expected.documentId||
        next.manifest.sections.find(s=>s.profession===next.profession)?.projectId!==saved)
      throw Error(t("Native save receipt did not correlate.","原生保存收据未关联。"));
    props.onManifest(next.manifest,manifestKey(before.manifest)===manifestKey(next.manifest)?manifestSha:undefined);
    op.setMessage({kind:"success",text:next.branchOnly?t("Private branch saved; not published.","私有分支已保存，未合入。"):t("Selected compartment published by native host.","所选专业舱已由原生宿主发布。")});
  };
  return <section className="engineering-tab engineering-professions" aria-label={t("Profession compartments","四专业分舱")}>
    <h3>{t("Profession compartments","四专业分舱")}</h3>
    <label className="engineering-field">{t("App-owned bundle ID","应用托管工程 ID")}<input value={bundleId} onChange={e=>setBundleId(e.target.value)} spellCheck={false} disabled={op.busy}/></label>
    <button type="button" disabled={!isOwnedId(bundleId.trim())||op.busy} onClick={()=>void op.run(async()=>{await readBaseline(bundleId.trim());})}>{t("Read pinned manifest (no geometry loading)","读取固定清单（不加载几何）")}</button>
    <details className="engineering-editor"><summary>{t("Create from four native projects","由四个原生工程创建")}</summary>
      {PROFESSIONS.map(p=><label className="engineering-field" key={p}>{names[p][zh?1:0]}<input value={sourceIds[p]} onChange={e=>setSourceIds(prev=>({...prev,[p]:e.target.value}))} spellCheck={false} disabled={op.busy}/></label>)}
      <label className="engineering-field">{t("Explicit anchor JSON (optional, [] if none)","显式锚点 JSON（可选，无则 []）")}<textarea rows={4} value={anchorJson} onChange={e=>setAnchorJson(e.target.value)} spellCheck={false} disabled={op.busy}/></label>
      <button type="button" disabled={op.busy||!PROFESSIONS.every(p=>isOwnedId(sourceIds[p].trim()))} onClick={()=>void op.run(create)}>{t("Create native bundle","创建原生分舱工程")}</button>
    </details>
    {manifest&&<>
      <p>{t("Generation","工程代次")} {manifest.generation} · <code title={manifestSha}>{manifestSha?manifestSha.slice(0,12)+"…":t("SHA not yet pinned","摘要待固定")}</code></p>
      <p className="engineering-note">{t("Section SHA values pin archive bytes. Unopened compartments are not live models; full inspection is explicit and read-only.","分舱摘要固定归档字节。未打开分舱不是实时模型；全量核验显式执行且只读。")}</p>
      <div className="engineering-profession-grid">{PROFESSIONS.map(p=>{
        const row=manifest.sections.find(s=>s.profession===p)!;
        const isActive=activeManifest&&activeStage.profession===p;
        const inspected=inspectionFresh?inspection.sections.find(s=>s.profession===p):undefined;
        return <article className="engineering-card" key={p}>
          <label><input type="radio" name="engineering-profession" value={p} checked={profession===p} onChange={()=>setProfession(p)} disabled={op.busy}/>{names[p][zh?1:0]}</label>
          <small>{row.projectId}</small><small title={row.sha256}>SHA {row.sha256.slice(0,16)}…</small>
          <small>{Math.ceil(row.byteLength/1024)} KiB · {isActive?t("Live native stage","实时原生会话"):t("Not loaded / pinned","未加载 / 已固定")}</small>
          {inspected&&<small>{t("Read-only verified","只读核验通过")} · {t("revision","修订")} {inspected.revision} · {inspected.bodyCount} {t("bodies","实体")}</small>}
        </article>;
      })}</div>
      <div className="engineering-actions">
        <button type="button" disabled={op.busy||!manifestSha||!manifest.sections.some(s=>s.profession===profession)} onClick={()=>void op.run(open)}>{t("Open selected compartment","打开所选专业")}</button>
        <button type="button" disabled={op.busy} onClick={()=>void op.run(inspect)}>{t("Explicit full inspection (read-only)","显式全量核验（只读）")}</button>
        <button type="button" disabled={op.busy||!activeStage||!scope?.ready} onClick={()=>void op.run(save)}>{t("Save live compartment","保存当前专业舱")}</button>
      </div>
      {activeStage&&!activeManifest&&<p role="status" className="engineering-note">{t("Active stage manifest differs; refresh baseline before opening another compartment.","当前会话清单不同，请刷新基线后再打开其他专业。")}</p>}
      <details><summary>{t("Cross-profession anchors","跨专业锚点")} ({manifest.anchors.length})</summary>
        <p className="engineering-note">{inspectionFresh?t("Read-only inspection of this pinned saved generation.","该固定已保存代次的只读核验。"):
          t("Selected-stage opening receipt only. Refresh Lineage for current edited references.","仅为所选会话打开时收据；当前编辑引用请刷新谱系。")}</p>
        {(manifest.anchors as Anchor[]).map(a=>{
          const statuses=inspectionFresh?inspection.anchorEndpoints:activeManifest?activeStage.anchorEndpoints as AnchorStatus[]:[];
          const status=statuses.find(s=>s?.id===a.id);
          return <div className="engineering-row" key={a.id}><strong>{a.id}</strong><small>{names[a.sourceProfession][zh?1:0]} {a.sourceNativeId??t("project","工程")} → {names[a.targetProfession][zh?1:0]} {a.targetNativeId}</small>
            <small>{t("Source","源")}: {status?.source??"notLoaded"} · {t("Target","目标")}: {status?.target??"notLoaded"}</small></div>;
        })}
      </details>
    </>}
    <Notice message={op.message}/>
  </section>;
}
