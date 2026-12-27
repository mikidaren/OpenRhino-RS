import type {AppLanguage} from "../i18n";

export interface FloorLevelProgress {
  level_id:string;
  elevation_mm:number;
  group?:string;
  anchor_id?:string;
  world_anchor_xy_mm?:readonly [number,number];
}
export interface ScheduleEvidenceReview {
  schema:"tomoai.schedule-evidence-review/1";
  attempt:number;
  ready:boolean;
  source_registration_ready?:boolean;
  concept_execution_ready?:boolean;
  measurement_verified?:boolean;
  declared_subject?:string;
  subject?:string;
  missing?:readonly {level_id:string;missing:readonly string[]}[];
  global_missing?:readonly string[];
  remaining_decision_turns?:number;
  remaining_reported_token_allowance?:number;
  remaining_task_seconds?:number;
}
export interface NativeFloorProgress {
  schedule_evidence_review?:ScheduleEvidenceReview|null;
  phase:string;
  sequence:number;
  subject?:string|null;
  planned_levels?:readonly FloorLevelProgress[]|null;
  current_level?: (FloorLevelProgress & {index:number;total:number})|null;
  accepted_floors?:readonly (FloorLevelProgress & {native_revision?:number;native_occurrences?:number})[];
  current_review?:string|null;
  preview_sha256?:string|null;
  preview_level_id?:string|null;
  preview_revision?:number|null;
  completed?:boolean;
}
export interface FloorProgressImage {sha256:string;image:string}

export function NativeTomoAIProgress({progress,planningOutcome,image,canInspect,blocked,language,inspect}:{progress:NativeFloorProgress;planningOutcome?:string;image?:FloorProgressImage;canInspect:boolean;blocked:boolean;language:AppLanguage;inspect:()=>void}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const p=progress,level=p.current_level,accepted=p.accepted_floors??[];
  const registered=Array.isArray(p.planned_levels)&&p.planned_levels.length>0;
  const nonBuilding=p.subject==="non_building_component";
  const evidenceIncomplete=planningOutcome==="schedule_not_ready"&&p.phase==="incomplete"&&accepted.length===0&&!p.preview_sha256;
  const retainedDraft=accepted.length>0||!!p.preview_sha256;
  const evidence=p.schedule_evidence_review?.schema==="tomoai.schedule-evidence-review/1"?p.schedule_evidence_review:undefined;
  const phase=({level_schedule:evidence&&evidence.ready===false?t("Completing drawing evidence and common anchor","补齐楼层图纸证据与共锚点"):t("Establishing elevations and common anchor","定标高、共锚点"),anchor_registration:t("Preparing the nominal common anchor","准备概念共锚点"),floor_building:t("Building the current floor","正在建当前层"),floor_review:t("Reviewing cumulative native floor draft","正在复核本层累计模型"),floor_accepted:t("Floor review accepted","本层已复核通过"),complete:nonBuilding?t("Component review accepted","构件复核已通过"):t("All planned floors accepted","已完成全部计划楼层"),incomplete:evidenceIncomplete?t("Drawing evidence needs completion; no native geometry generated","识图证据待补全；尚未生成原生几何"):retainedDraft?t("Incomplete; isolated draft retained","尚未完成，已保留隔离草案"):t("Incomplete; no native draft verified","尚未完成；未验证原生草案"),component_review:t("Non-building component review","非建筑构件审查")} as Record<string,string>)[p.phase]??t("Working on local source","正在处理本地来源");
  const previewAvailable=typeof p.preview_sha256==="string"&&!!p.preview_sha256;
  const ack=p.current_review=== "accepted"?t("Accepted","通过"):p.current_review==="revise"?t("Revision requested","要求修改"):p.current_review==="incomplete"?t("Not accepted","未通过"):p.current_review==="pending"?t("Awaiting actual review","等待真实复核"):undefined;
  return <section className="native-tomoai__attachment" aria-label={t("Progressive floor modeling","逐层建模进度")}>
    <strong>{t("Progressive floor modeling","逐层建模进度")}</strong>
    <p>{phase}</p>
    {evidence&&<div><small>{t("Source evidence review","识图证据复核")} #{evidence.attempt} · {evidence.ready?(evidence.source_registration_ready===false?t("Adjustable concept may proceed; source registration unverified","可继续可调概念建模；源图配准未验证"):t("Accepted for floor planning","已具备楼层规划证据")):t("Evidence incomplete","证据待补全")}</small>{!evidence.ready&&((evidence.global_missing?.length??0)>0||(evidence.missing?.length??0)>0)&&<details><summary>{t("Missing source evidence","待补证项")}</summary><ul>{evidence.global_missing?.map((v,i)=><li key={i}>{v}</li>)}{evidence.missing?.map(row=><li key={row.level_id}>{row.level_id}: {row.missing.join(", ")}</li>)}</ul></details>}<small>{evidence.remaining_decision_turns!=null&&<>{t("Remaining decisions","剩余决策轮次")}: {evidence.remaining_decision_turns} · </>}{evidence.remaining_reported_token_allowance!=null&&<>{t("Remaining token allowance","剩余 Token 额度")}: {evidence.remaining_reported_token_allowance.toLocaleString("en-US")} · </>}{evidence.remaining_task_seconds!=null&&<>{t("Remaining task time","剩余任务时间")}: {evidence.remaining_task_seconds}s</>}</small></div>}
    {!nonBuilding&&<small>{t("Elevations","标高")}: {registered?t("Nominal schedule established","概念标高清单已确定"):t("Not established yet","尚未确定")} · {t("Common anchor","共锚点")}: {registered?t("Nominal anchor established","概念锚点已确定"):t("Not confirmed","尚未确认")}</small>}
    {level&&<p><strong>{t("Current floor","当前楼层")} {level.index}/{level.total}</strong> · {level.level_id} · Z {level.elevation_mm} mm{level.anchor_id&&<> · {t("Anchor","锚点")} {level.anchor_id}</>}{level.world_anchor_xy_mm&&<> · XY [{level.world_anchor_xy_mm.join(", ")}] mm</>}</p>}
    {p.planned_levels?.length? <details><summary>{t("Planned levels","已计划楼层")} ({p.planned_levels.length})</summary><ol>{p.planned_levels.map(l=><li key={l.level_id}>{l.level_id} · Z {l.elevation_mm} mm{accepted.some(a=>a.level_id===l.level_id)?` · ${t("Accepted","已通过")}`:""}</li>)}</ol></details>:null}
    {ack&&<small>{t("Current review","当前复核")}: {ack}</small>}
    {previewAvailable?<><button type="button" disabled={!canInspect||blocked} onClick={inspect}>{t("Inspect cumulative native preview","查看累计原生预览")}{p.preview_level_id?` · ${p.preview_level_id}`:""}</button>{image&&image.sha256===p.preview_sha256&&<figure><img alt={t("Actual cumulative native floor render","真实累计楼层原生渲染")} src={image.image} style={{maxWidth:"100%"}}/><figcaption>{t("Read-only isolated draft; no project write","只读隔离草案，未写入当前项目")}{p.preview_level_id?` · ${p.preview_level_id}`:""}{p.preview_revision!=null?` · rev ${p.preview_revision}`:""}</figcaption></figure>}</>:<small>{t("No native stage preview available yet","尚未生成原生阶段预览")}</small>}
    {p.completed!==true&&<small>{nonBuilding?t("Apply remains unavailable until the component review is accepted.","构件复核通过前不可应用。"):t("Apply remains unavailable until the complete floor workflow is accepted.","全部楼层完成并验收前，不可应用整体模型。")}</small>}
  </section>;
}
