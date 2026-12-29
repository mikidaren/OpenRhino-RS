import {Controls,type Display} from "../bim/dxfCaseOverlay";
import type {AgentAttachment} from "../app/nativeTomoAiAttachments";
import type {AppLanguage} from "../i18n";

const units = ["mm","cm","m"] as const;
export interface DxfCaseOptions {
  architectureId:string; structureId:string; sharedUnits?:(typeof units)[number]; allowLocalFallback:boolean;
}
export interface DxfCaseDraft extends DxfCaseOptions {
  display?:Display;dismissed?:boolean;
  allowText:boolean; allowDerivedText:boolean;
}
export function newDxfCaseDraft():DxfCaseDraft {
  return {architectureId:"",structureId:"",allowLocalFallback:false,allowText:false,allowDerivedText:false};
}
type Translate=(en:string,zh:string)=>string;
export function NativeTomoAIDxfCase({attachments,draft,disabled,language,edit}:{
  attachments:readonly AgentAttachment[]; draft:DxfCaseDraft; disabled:boolean;
  language:AppLanguage; edit:(patch:Partial<DxfCaseDraft>)=>void;
}){
  const t:Translate=(en,zh)=>language==="zh-CN"?zh:en;
  const roles=[
    ["architectureId","structureId",t("Architecture DXF","建筑 DXF")],
    ["structureId","architectureId",t("Structure DXF","结构 DXF")],
  ] as const;
  return <>{draft.architectureId&&draft.structureId&&(draft.dismissed?<button type="button" onClick={()=>edit({dismissed:false})}>{t("Restore underlays","恢复底图")}</button>:<Controls draft={draft} edit={edit} zh={language==="zh-CN"}/>)}<fieldset disabled={disabled}>
    <legend>{t("Paired DXF case","建筑与结构 DXF 联合建模")}</legend>
    <p>{t("Quick · Whole project. Builds an isolated draft for review. No supervisor, public search, or automatic apply.","快速 · 整个项目。生成隔离草案供审核，不调用监督模型、不检索公开资料、不自动应用。")}</p>
    {roles.map(([role,other,label])=><label key={role}>{label}
      <select aria-label={label} value={draft[role]} onChange={e=>edit({[role]:e.target.value})}>
        <option value="">{t("Select a drawing","选择图纸")}</option>
        {attachments.map((a,i)=><option key={a.id} value={a.id} disabled={draft[other]===a.id}>{i+1}. {a.name}</option>)}
      </select>
    </label>)}
    <label>{t("Shared DXF units","共同图纸单位")}
      <select aria-label={t("Shared DXF units","共同图纸单位")} value={draft.sharedUnits??""} onChange={e=>edit({sharedUnits:units.find(unit=>unit===e.target.value)})}>
        <option value="">{t("Use drawing declarations","按图纸声明")}</option>
        {units.map(unit=><option key={unit} value={unit}>{unit}</option>)}
      </select>
    </label>
    <small>{t("If either drawing has no declared unit, choose the unit intended for both drawings.","如其中一份图纸未声明单位，请选择两份图纸共同使用的实际单位。")}</small>
    <label>{t("Send prompt to configured model","将请求发送给已配置模型")}
      <input type="checkbox" checked={draft.allowText} onChange={e=>edit({allowText:e.target.checked})}/>
    </label>
    <label>{t("Allow derived case status","授权发送联合建模的派生状态")}
      <input type="checkbox" checked={draft.allowDerivedText} onChange={e=>edit({allowDerivedText:e.target.checked})}/>
    </label>
    <small>{t("Only the prompt and derived case status go to the configured model; raw DXFs stay local.","只向已配置模型发送文字要求和联合建模的派生状态，原始 DXF 留在本机。")}</small>
    <label>{t("Allow isolated local fallback","允许本地隔离重建")}
      <input type="checkbox" checked={draft.allowLocalFallback} onChange={e=>edit({allowLocalFallback:e.target.checked})}/>
    </label>
    <small>{t("If the model is unavailable, allow a local-only draft for review instead of stopping.","若模型不可用，允许生成纯本地草案供审核，否则停止。")}</small>
  </fieldset></>;
}
export interface DxfCaseProgress {state:string;completedStages?:number}
export function NativeTomoAIDxfCaseProgress({progress,language}:{progress:DxfCaseProgress;language:AppLanguage}){
  const t:Translate=(en,zh)=>language==="zh-CN"?zh:en;
  const {state,completedStages}=progress;
  const labels=new Map<string,string>([
    ["source_case_ready",t("drawings accepted","已接收图纸")],
    ["running",t("running","运行中")],
    ["cancellation_requested",t("stop requested","已请求停止")],
    ["preview",t("ready for review","待审核")],
    ["completed",t("completed","已结束")],
    ["cancelled",t("cancelled","已取消")],
    ["failed",t("failed","失败")],
    ["case_paused_at_completed_stage",t("paused after a completed stage","已完成当前阶段，暂时停止")],
    ["source_evidence_only",t("source evidence only","仅有源图证据")],
    ["source_bound_partial_ifc_ready",t("partial IFC ready","部分 IFC 已就绪")],
    ["source_bound_native_candidate_ready",t("native candidate reported, awaiting verification","已报告原生候选，尚待核验")],
    ["unknown_no_replay",t("outcome unknown; no repeat request sent","结果未知，未重发请求")],
    ["finished_without_verified_draft",t("finished without a verified draft","已结束，无已核验草案")],
    ["isolated_native_draft_verified",t("isolated native draft verified","已核验原生隔离草案")],
  ]);
  const stateLabel=labels.get(state)??t("status received","已收到状态");
  return <><small>{t("Paired DXF case","建筑与结构 DXF 联合建模")}: {stateLabel}
    {typeof completedStages==="number"&&Number.isSafeInteger(completedStages)&&completedStages>=0? ` · ${t("Completed stages","已完成阶段")}: ${completedStages}`:""}
  </small><small style={{display:"block",lineHeight:1.6}}>{t("Workflow · Registration → Levels & axes → Structure → Envelope → Openings → Stairs & rails → Independent review","流程 · 图纸配准 → 标高与轴网 → 主体结构 → 围护 → 洞口 → 楼梯栏杆 → 独立验收")}</small></>;
}
