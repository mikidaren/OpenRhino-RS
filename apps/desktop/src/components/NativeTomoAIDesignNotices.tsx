import {reviewConflictMarkers,type ConflictMarker} from "../viewport/nativeReviewConflictOverlay";
import type {AppLanguage} from "../i18n";

type SourceReference={kind?:string;image_index?:number;sheet_id?:string;receipt_id?:string;region_xy?:readonly number[];source_sha256?:string};
type Member={instance?:string;member?:string;bounds_mm?:readonly (readonly number[])[]};
export interface DesignConfirmationNotice {
  kind?:string;classification?:string;confirmation_required?:boolean;notice?:string;
  source_sha256?:string;levels?:readonly {level_id?:string;elevation_mm?:number}[];
  conflict?:{classification?:string;state?:string;level_id?:string;conflict_count?:number;examples_omitted?:number;examples?:readonly {kind?:string;current?:Member;accepted?:Member;positive_nominal_overlap_mm?:readonly number[]}[];measurement_verified?:boolean;accepted_floor_immutable?:boolean}|null;
  source_context?:{source_sha256?:string;plan_reference?:SourceReference|null;elevation_references?:readonly SourceReference[];registration?:{anchor_id?:string;declared_basis?:string}}|null;
  local_change?:{level_id?:string;state?:string;classification?:string;before_checkpoint_sha256?:string;after_checkpoint_sha256?:string;source_consistency_verified?:boolean;accepted_predecessor_preserved?:boolean;user_confirmation_notice?:string}|null;
}

export function NativeTomoAIDesignNotices({notices,language,onLocate}:{notices?:readonly DesignConfirmationNotice[]|null;language:AppLanguage;onLocate?:(marker:ConflictMarker)=>void}){
  if(!notices?.length)return null;
  const markers=reviewConflictMarkers(notices);
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const category=(v?:string)=>({evidence_insufficient:t("Insufficient source evidence","图纸证据不足"),ai_modeling_error:t("AI modeling correction","AI 建模错误修正"),source_design_conflict:t("Source drawing design discrepancy","原图设计不一致"),drawing_conflict:t("Source drawing design discrepancy","原图设计不一致") } as Record<string,string>)[v??""]??(v||t("Unclassified","尚未分类"));
  const hash=(v?:string)=>v?v.slice(0,12):undefined;
  const member=(m?:Member)=>[m?.instance,m?.member].filter(Boolean).join(" / ");
  const reference=(r:SourceReference)=><>{r.kind??t("Source view","源图视图")}{r.image_index!=null?` #${r.image_index}`:""}{r.sheet_id?` · ${r.sheet_id}`:""}{r.receipt_id?` · ${r.receipt_id}`:""}{r.region_xy?` · XY [${r.region_xy.join(", ")}]`:""}</>;
  return <section className="native-tomoai__attachment" aria-label={t("Architectural design confirmation notices","建筑设计变更与待确认事项")}>
    <strong>{t("Design change and confirmation notices","设计变更与待确认事项")} ({notices.length})</strong>
    <small>{t("Review any proposed departure from the drawing before applying. Nominal collision resolution is not measured design approval.","应用前核对任何偏离原图的变更。名义几何冲突已解除，不等于测量或设计验收。")}</small>
    {notices.map((n,i)=>{const c=n.conflict,m=n.local_change,s=n.source_context;return <article key={i} className="native-tomoai__attachment">
      <strong>{n.confirmation_required===true?t("Architect confirmation required","待建筑师确认"):t("Review note","复核记录")} · {category(n.classification??c?.classification??m?.classification)}{(c?.level_id??m?.level_id)?` · ${c?.level_id??m?.level_id}`:""}</strong>
      {n.kind==="source_alignment_confirmation"&&<p>{t("Nominal drawing alignment remains unverified.","图纸名义配准尚未核实。")}{n.levels?.map(l=>` ${l.level_id??""}${l.elevation_mm!=null?` (${l.elevation_mm} mm)`:""}`).join(" · ")}</p>}
      {c&&<p>{t("Observed nominal conflicts","检测到名义冲突")}{c.conflict_count!=null?`: ${c.conflict_count}`:""}. {c.accepted_floor_immutable===true?t("Previously accepted floor held unchanged.","此前验收楼层保留不变。"):""}</p>}
      {m&&<p>{m.state==="actual_nominal_cross_floor_conflict_resolved_before_append"?t("Current floor geometry locally revised; nominal conflict cleared.","已局部修改当前楼层几何，名义冲突已解除。"):m.state}{m.accepted_predecessor_preserved===true?t(" Accepted predecessor preserved."," 此前验收模型保持原状。"):""}{m.source_consistency_verified===false?t(" Source consistency is not verified."," 尚未核实与原图一致。"):""}</p>}
      {m?.before_checkpoint_sha256&&m.after_checkpoint_sha256&&<small>{t("Native revision evidence","原生变更证据")}: {hash(m.before_checkpoint_sha256)} → {hash(m.after_checkpoint_sha256)}</small>}
      {(s||n.source_sha256||c?.examples?.length||n.notice||m?.user_confirmation_notice)&&<details><summary>{t("Source evidence and conflict details","源图证据及冲突细节")}</summary>
        {(s?.source_sha256??n.source_sha256)&&<small>{t("Source SHA-256","源图 SHA-256")}: {hash(s?.source_sha256??n.source_sha256)}</small>}
        {s?.plan_reference&&<p>{t("Plan","平面")}: {reference(s.plan_reference)} ({t("raw source coordinates","原始图纸坐标")})</p>}
        {s?.elevation_references&&<p>{t("Elevation/section references","立面/剖面引用")}: {s.elevation_references.length}{s.elevation_references.map((r,j)=><span key={j}> · {reference(r)}</span>)}</p>}
        {s?.registration?.anchor_id&&<small>{t("Nominal anchor","名义锚点")}: {s.registration.anchor_id}</small>}
        {c?.examples?.map((row,j)=><p key={j}>{row.kind==="material_overlap"?t("Nominal material overlap","名义材料交叠"):row.kind}: {member(row.current)} ↔ {member(row.accepted)}{row.positive_nominal_overlap_mm?` · ${row.positive_nominal_overlap_mm.join(" × ")} mm`:""}{row.current?.bounds_mm&&<small> · {t("Current bounds","当前边界")} {JSON.stringify(row.current.bounds_mm)}</small>}{row.accepted?.bounds_mm&&<small> · {t("Accepted bounds","已验收边界")} {JSON.stringify(row.accepted.bounds_mm)}</small>}</p>)}
        {onLocate&&markers.filter(marker=>marker.key.startsWith(i+":")).map(marker=><button type="button" key={marker.key} onClick={()=>onLocate(marker)}>{t("Locate nominal evidence","定位名义证据")} · {marker.side} · {marker.level}</button>)}
        {!!c?.examples_omitted&&<small>{t("Additional conflict examples omitted","另有冲突示例未列出")}: {c.examples_omitted}</small>}
        {n.notice&&<p>{n.notice}</p>}{m?.user_confirmation_notice&&<p>{m.user_confirmation_notice}</p>}
      </details>}
    </article>;})}
  </section>;
}