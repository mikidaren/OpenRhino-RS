import {invoke as nativeInvoke} from "@tauri-apps/api/core";
import {useRef,useState} from "react";
import type {EngineeringTabProps} from "./engineeringTypes";
import type {Manifest} from "./stageBridge";

type Reference={kind:string;originalNativeId?:string;id?:string;itemId?:string;briefId?:string;role?:string;assignment?:unknown;endpoint?:string;ifc?:unknown};
type Candidate={geometry:{entityId:string;bodyId?:string|null;objectId?:string|null;areaM2?:number|null;volumeM3?:number|null};areaFraction:number|null;volumeFraction:number|null};
export type Ambiguity={revision:number;component:number;kind:"split"|"merge"|"replace";candidates:Candidate[];affectedReferences:Reference[]};
type Resolution={kind:"assign";targetId:string}|{kind:"splitProportionally";basis:"area"|"volume"}|{kind:"confirmMerge"}|{kind:"confirmMergeWithAssignment";sourceId:string};
type Decision={revision:number;component:number;actor:string;reason:string;resolution:Resolution};
type LineageReceipt={
  revision:number;ledgerSha256:string;professionManifest:Manifest|null;observationWarningRevision?:number;
  report:{schema:string;activeRevisions:number[];activeEdges:{revision:number;component:number}[];
    decisions:Decision[];ambiguities:Ambiguity[];gaps:{revision:number;diagnostic:string;touchedIds:string[]}[];
    references:{reference:Reference;targets:{nativeId:string;nativeKind:string;share:number|null}[];unresolvedRevisions:number[];superseded:boolean}[]};
  program?:unknown;
};
type Pin={documentId:string;revision:number};
export type Choice={kind:""|"assign"|"splitProportionally"|"confirmMerge"|"confirmMergeWithAssignment";target:string;basis:"area"|"volume"|"";source:string;actor:string;reason:string};
const emptyChoice:Choice={kind:"",target:"",basis:"",source:"",actor:"",reason:""};
const hash=(s:unknown):s is string=>typeof s==="string"&&/^[a-f0-9]{64}$/.test(s);
const key=(a:Ambiguity)=>a.revision+":"+a.component;
export function selectedLineageResolution(ambiguity:Ambiguity|undefined,choice:Choice):Resolution|undefined{
    if(!ambiguity||ambiguity.kind==="replace")return undefined;
    const split=choice.kind==="assign"||choice.kind==="splitProportionally";
    if((split&&ambiguity.kind!=="split")||(!split&&ambiguity.kind!=="merge"))return undefined;
    switch(choice.kind){
      case "assign":return ambiguity?.candidates.some(c=>c.geometry.entityId===choice.target)?{kind:"assign",targetId:choice.target}:undefined;
      case "splitProportionally":
        if(choice.basis&&ambiguity.candidates.length>1&&ambiguity.candidates.every(c=>{
          const n=choice.basis==="area"?c.areaFraction:c.volumeFraction;
          return typeof n==="number"&&Number.isFinite(n)&&n>0;
        }))
          return {kind:"splitProportionally",basis:choice.basis};
        return undefined;
      case "confirmMerge":return {kind:"confirmMerge"};
      case "confirmMergeWithAssignment":return choice.source.trim()?{kind:"confirmMergeWithAssignment",sourceId:choice.source.trim()}:undefined;
      default:return undefined;
    }
  }
export function LineageTab(props:EngineeringTabProps){
  const call=props.invoke??nativeInvoke;
  const t=(zh:string,en:string)=>props.language.startsWith("zh")?zh:en;
  const [state,setState]=useState<{pin:Pin;value:LineageReceipt}>();
  const [selected,setSelected]=useState<string>("");
  const [choice,setChoice]=useState<Choice>(emptyChoice);
  const [busy,setBusy]=useState(false),[error,setError]=useState("");
  const lock=useRef(false);
  const same=(pin:Pin)=>{const s=props.current();return !!s?.ready&&s.documentId===pin.documentId&&s.revision===pin.revision;};
  const validate=(r:LineageReceipt,pin:Pin)=>{
    if(!r||r.revision!==pin.revision||!hash(r.ledgerSha256)||r.report?.schema!=="tomo.reference-lineage-report/1"||
       !Array.isArray(r.report.ambiguities)||!Array.isArray(r.report.references)||!Array.isArray(r.report.gaps)||!Array.isArray(r.report.decisions)||
       r.report.ambiguities.some(a=>!Number.isSafeInteger(a.revision)||!Number.isSafeInteger(a.component)||!Array.isArray(a.candidates)||!Array.isArray(a.affectedReferences)))throw Error(t("原生谱系回执无效。","Native lineage receipt is invalid."));
  };
  const read=async()=>{
    if(lock.current)return;
    const scope=props.current();
    if(!scope?.ready){setError(t("请先打开已绑定的原生工程。","Open a bound native project first."));return;}
    const pin={documentId:scope.documentId,revision:scope.revision};
    lock.current=true;setBusy(true);setError("");
    try{
      const result=await call<LineageReceipt>("project_library_lineage_v1",{documentId:pin.documentId,expectedRevision:pin.revision});
      validate(result,pin);
      if(!same(pin))throw Error(t("文档或修订已变化，请重新读取。","The document or revision changed; refresh lineage."));
      setState({pin,value:result});setSelected("");setChoice(emptyChoice);
    }catch(e){setError(String(e));}finally{lock.current=false;setBusy(false);}
  };
  const ambiguity=state?.value.report.ambiguities.find(a=>key(a)===selected);
  const change=(patch:Partial<Choice>)=>setChoice(c=>({...c,...patch}));
  const resolution=()=>selectedLineageResolution(ambiguity,choice);
  const resolve=async()=>{
    const r=resolution();
    if(lock.current||!state||!ambiguity||!r||!choice.actor.trim()||!choice.reason.trim())return;
    const {pin,value}=state;
    if(!same(pin)){setError(t("文档或修订已变化，拒绝旧裁决。","This decision belongs to a stale document or revision."));return;}
    lock.current=true;setBusy(true);setError("");
    const decision:Decision={revision:ambiguity.revision,component:ambiguity.component,actor:choice.actor.trim(),reason:choice.reason.trim(),resolution:r};
    try{
      const result=await call<LineageReceipt>("project_library_lineage_resolve_v1",{
        documentId:pin.documentId,expectedRevision:pin.revision,expectedLedgerSha256:value.ledgerSha256,decision,
      });
      validate(result,pin);
      if(!same(pin))throw Error(t("返回裁决已不属于当前视图，请重新读取。","The resolved receipt no longer belongs to the current view; refresh."));
      if(result.professionManifest){
        props.current()?.bridge?.updateManifest(pin.documentId,result.professionManifest);
        props.onManifest(result.professionManifest); // native lineage receipt has no canonical manifest SHA; never retain the old pin
      }
      setState({pin,value:result});setSelected("");setChoice(emptyChoice);
    }catch(e){setError(String(e));}finally{lock.current=false;setBusy(false);}
  };
  const current=state? same(state.pin):false;
  const percent=(n:number|null)=>typeof n==="number"&&Number.isFinite(n)?(n*100).toFixed(2)+"%":t("未认证","Unverified");
  const value=(n:number|null|undefined,unit:string)=>typeof n==="number"?n.toLocaleString(undefined,{maximumFractionDigits:6})+" "+unit:t("未认证","Unverified");
  return <section className="engineering-tab" aria-label={t("语义谱系","Semantic lineage")}>
    <h3>{t("语义谱系与专业引用","Semantic lineage and professional references")}</h3>
    <p>{t("该面板读取实际原生编辑回执。未决歧义不会自动分配；裁决会由原生宿主重新核对。","Read actual native edit receipts. Unresolved references are not assigned automatically; decisions are revalidated by the native host.")}</p>
    <button type="button" disabled={busy} onClick={()=>void read()}>{t("读取当前谱系","Read current lineage")}</button>
    {error&&<p role="alert">{error}</p>}
    {state&&<><p>{t("文档","Document")}: <code>{state.pin.documentId}</code> · {t("修订","Revision")} {state.pin.revision}<br/>{t("谱系 SHA-256","Ledger SHA-256")}: <code>{state.value.ledgerSha256}</code></p>
      {!current&&<p role="alert">{t("此回执已过期，请重新读取。","This receipt is stale. Refresh before deciding.")}</p>}
      {state.value.observationWarningRevision!=null&&<p role="alert">{t("原生观测缺口修订","Observation warning at revision")} {state.value.observationWarningRevision}</p>}
      {state.value.report.gaps.map((gap,i)=><p role="alert" key={i}>{t("谱系缺口","Lineage gap")} #{gap.revision}: {gap.diagnostic} {gap.touchedIds.join(", ")}</p>)}
      <h4>{t("未决歧义","Open ambiguities")} ({state.value.report.ambiguities.length})</h4>
      {state.value.report.ambiguities.map(a=><article key={key(a)} className="engineering-card">
        <h5>#{key(a)} {a.kind}</h5>
        <ul>{a.candidates.map(c=><li key={c.geometry.entityId}><code>{c.geometry.entityId}</code> · {value(c.geometry.areaM2,"m²")} ({percent(c.areaFraction)}) · {value(c.geometry.volumeM3,"m³")} ({percent(c.volumeFraction)})
          {props.highlight&&<button type="button" disabled={!current||busy} onClick={()=>{if(same(state.pin)&&props.highlight)void Promise.resolve(props.highlight(state.pin,[c.geometry.entityId])).then(ok=>{if(!ok)setError(t("当前原生视口不能可靠定位该实体，选区未改变。","The current native viewport cannot reliably highlight that entity; selection unchanged."));}).catch(e=>setError(String(e)));}}>{t("定位","Highlight")}</button>}
        </li>)}</ul>
        <details><summary>{t("受影响的引用","Affected references")} ({a.affectedReferences.length})</summary><pre>{JSON.stringify(a.affectedReferences,null,2)}</pre></details>
        <button type="button" disabled={busy||!current} aria-pressed={selected===key(a)} onClick={()=>{setSelected(key(a));setChoice(emptyChoice);}}>{t("选择裁决","Decide this event")}</button>
      </article>)}
      {ambiguity&&<fieldset disabled={busy||!current}>
        <legend>{t("明确裁决","Explicit decision")} #{selected}</legend>
        <label>{t("裁决方法","Resolution method")}<select aria-label={t("裁决方法","Resolution method")} value={choice.kind} onChange={e=>change({kind:e.target.value as Choice["kind"],target:"",basis:"",source:""})}>
          <option value="">{t("请选择","Choose…")}</option>
          {ambiguity.kind==="split"?<><option value="assign">{t("指派候选","Assign a candidate")}</option><option value="splitProportionally">{t("按原生度量比例拆分","Split by native measure")}</option></>:<><option value="confirmMerge">{t("确认合并","Confirm merge")}</option><option value="confirmMergeWithAssignment">{t("确认指定来源","Confirm with source assignment")}</option></>}
        </select></label>
        {choice.kind==="assign"&&<label>{t("实际目标实体","Actual target entity")}<select aria-label={t("实际目标实体","Actual target entity")} value={choice.target} onChange={e=>change({target:e.target.value})}><option value="">{t("请选择","Choose…")}</option>{ambiguity.candidates.map(c=><option key={c.geometry.entityId} value={c.geometry.entityId}>{c.geometry.entityId}</option>)}</select></label>}
        {choice.kind==="splitProportionally"&&<label>{t("比例依据","Allocation basis")}<select aria-label={t("比例依据","Allocation basis")} value={choice.basis} onChange={e=>change({basis:e.target.value as Choice["basis"]})}><option value="">{t("请选择","Choose…")}</option><option value="area">{t("认证面积","Certified area")}</option><option value="volume">{t("认证体积","Certified volume")}</option></select></label>}
        {choice.kind==="confirmMergeWithAssignment"&&<label>{t("明确原始来源实体 ID（原生宿主复核）","Explicit source entity ID (native host revalidates)")}<input value={choice.source} onChange={e=>change({source:e.target.value})}/></label>}
        <label>{t("裁决人","Decision author")}<input aria-label={t("裁决人","Decision author")} value={choice.actor} onChange={e=>change({actor:e.target.value})}/></label>
        <label>{t("裁决依据","Decision basis")}<textarea aria-label={t("裁决依据","Decision basis")} value={choice.reason} onChange={e=>change({reason:e.target.value})}/></label>
        <button type="button" disabled={!resolution()||!choice.actor.trim()||!choice.reason.trim()} onClick={()=>void resolve()}>{t("明确提交裁决","Submit explicit decision")}</button>
      </fieldset>}
      <details><summary>{t("实际引用状态","Actual reference states")} ({state.value.report.references.length})</summary><pre>{JSON.stringify(state.value.report.references,null,2)}</pre></details>
      <details><summary>{t("已记录裁决","Recorded decisions")} ({state.value.report.decisions.length})</summary><pre>{JSON.stringify(state.value.report.decisions,null,2)}</pre></details>
      {state.value.program!=null&&<details><summary>{t("关联任务书原生重算回执","Recomputed native program receipt")}</summary><pre>{JSON.stringify(state.value.program,null,2)}</pre></details>}
    </>}
  </section>;
}
