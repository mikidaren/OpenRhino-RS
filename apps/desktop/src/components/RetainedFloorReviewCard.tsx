import type {GoCatalog} from "./NativeTomoAIModelChoices";
import type {RetainedFloorReviewInspection} from "./NativeTomoAIPanel";
import type {AppLanguage} from "../i18n";
export function retainedReviewerOptions(installed:string|undefined,catalog:GoCatalog|undefined){
  const options=catalog?.models.filter(m=>m.selectable&&m.pngJpegVision).map(m=>({value:"opencode-go:"+m.id,label:"OpenCode Go / "+m.name+" ("+m.id+")"}))??[];
  if(installed&&!installed.startsWith("opencode-go:"))options.unshift({value:installed,label:installed});
  return options;
}
export function RetainedFloorReviewCard({inspection,selected,defaultSupervisor,catalog,language,inspect,choose,refresh,review}:{inspection?:RetainedFloorReviewInspection;selected:string;defaultSupervisor?:string;catalog?:GoCatalog;language:AppLanguage;inspect:()=>void;choose:(value:string)=>void;refresh?:()=>void;review?:()=>void}){
  const t=(en:string,zh:string)=>language==="zh-CN"?zh:en;
  const options=retainedReviewerOptions(defaultSupervisor,catalog);
  const role=options.find(m=>m.value===selected);
  return <div>
    <button type="button" onClick={inspect}>{t("Check retained floor for review","检查待监督楼层")}</button>
    {inspection&&(inspection.eligible?<div>
      <small>{t("Unreviewed native floor","待监督原生楼层")} · rev {inspection.revision} · {inspection.occurrences} {t("occurrences","实例")}</small>
      <small>{t("Prior builder","原建模")}: {inspection.builderProvider}:{inspection.builderModel}</small>
      <small>{t("Prior supervisor","原监督")}: {inspection.supervisorProvider}:{inspection.supervisorModel}</small>
      <small>{t("Prior reported tokens","前段已报告 Token")}: {inspection.priorReportedTokens?.toLocaleString("en-US")} · {t("Remaining allowance","剩余额度")}: {inspection.remainingTokens?.toLocaleString("en-US")} · {inspection.remainingSeconds}s</small>
      {refresh&&<button type="button" onClick={refresh}>{t("Refresh OpenCode Go reviewer catalogue","刷新 OpenCode Go 监督模型目录")}</button>}
      <label>{t("Choose reviewer for this floor","选择本层监督模型")} <select value={selected} onChange={e=>choose(e.target.value)}>
        <option value="">{t("Choose explicitly","请选择")}</option>{options.map(m=><option key={m.value} value={m.value}>{m.label}</option>)}
      </select></label>
      <button type="button" disabled={!role||!review} onClick={review}>{role?t("Review this retained floor with ","监督此层 · ")+role.label:t("Review this retained floor","监督此层")}</button>
      <small>{t("One new supervisor request using the retained source and preview, within the remaining task budget. No builder replay, model changes or Apply.","使用原来源及预览，在剩余预算内发起一次新监督请求。不重建、不改变模型、不应用。")}</small>
    </div>:<p>{inspection.reason}</p>)}
  </div>;
}