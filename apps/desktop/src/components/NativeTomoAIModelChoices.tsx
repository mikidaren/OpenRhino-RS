import type {AppLanguage} from "../i18n";
export interface GoModel {
  id:string;name:string;canonicalId?:string|null;selectable:boolean;pngJpegVision:boolean;
  inputModalities:readonly string[];outputModalities:readonly string[];
  contextTokens?:number|null;inputTokens?:number|null;outputTokens?:number|null;
  inputPrice?:number|null;outputPrice?:number|null;cacheReadPrice?:number|null;
  structuredOutput:boolean;chatCompletions:boolean;
}
export interface GoCatalog {source:string;fetchedUnixSeconds:number;models:readonly GoModel[]}
export const goRoleModel=(catalog:GoCatalog|undefined,id:string|undefined)=>catalog?.models.find(m=>id==="opencode-go:"+m.id);
export function NativeTomoAIModelChoices({builder,supervisor,defaultBuilder,defaultSupervisor,catalog,visionRequired,professional,blocked,language,edit,refresh}:{builder:string;supervisor:string;defaultBuilder?:string;defaultSupervisor?:string;catalog?:GoCatalog;visionRequired:boolean;professional:boolean;blocked:boolean;language:AppLanguage;edit:(role:"builder"|"supervisor",model:string)=>void;refresh?:()=>void}){
  const t=(en:string,zh:string)=>language==="zh-CN"?zh:en;
  return <>
    {refresh&&<button type="button" disabled={blocked} onClick={refresh}>{t("Refresh OpenCode Go models","刷新 OpenCode Go 模型目录")}</button>}
    {catalog&&<small>{t("Official account catalogue; advertised capabilities and prices, not benchmark, live quota or availability guarantee.","官方账户目录；标称能力与价格，不代表实测质量、实时额度或可用性保证。")} · {new Date(catalog.fetchedUnixSeconds*1000).toLocaleString()} · {catalog.models.length} {t("models","个模型")}</small>}
    {catalog&&catalog.models.some(m=>!m.selectable)&&<details><summary>{t("Other catalogue models (current transport does not support)","其他目录模型（当前传输接口不支持）")}</summary>{catalog.models.filter(m=>!m.selectable).map(m=><small key={m.id}>{m.name} ({m.id}) · {m.chatCompletions?t("Incomplete advertised chat capacity","目录聊天能力不完整"):t("Not the supported chat-completions route","非现有 chat-completions 接口")}</small>)}</details>}
    {(["builder","supervisor"] as const).map(role=>{
      const initial=role==="builder"?defaultBuilder:defaultSupervisor;
      const selected=role==="builder"?builder:supervisor;
      const enabled=role==="builder"||professional;
      const rows=catalog?.models.filter(m=>m.selectable&&(!(role==="supervisor"||visionRequired)||m.pngJpegVision))??[];
      const chosen=goRoleModel(catalog,selected||initial);
      return <div key={role}><label>{role==="builder"?t("Builder provider / model","建模 Agent 提供商 / 模型"):t("Supervisor provider / model","监督 Agent 提供商 / 模型")}
        <select disabled={blocked||!enabled||(!initial&&!rows.length)} value={selected} onChange={e=>edit(role,e.target.value)}>
          <option value="">{t("Installed default","已安装默认")}{initial?" · "+initial:""}</option>
          {rows.map(m=><option value={"opencode-go:"+m.id} key={m.id}>OpenCode Go / {m.name} ({m.id})</option>)}
        </select></label>
        {chosen&&<small>{chosen.pngJpegVision?t("Text + PNG/JPEG","文字 + PNG/JPEG"):t("Text only for this workflow","本流程仅文字")} · {t("Context","上下文")} {chosen.contextTokens?.toLocaleString()??"—"} · {chosen.inputTokens!=null&&<>{t("Input","输入")} {chosen.inputTokens.toLocaleString()} · </>}{t("Output","输出")} {chosen.outputTokens?.toLocaleString()??"—"} · {t("Catalog price (input/output)","目录价格（输入/输出）")} {chosen.inputPrice??"—"} / {chosen.outputPrice??"—"} {chosen.cacheReadPrice!=null&&(" · "+t("cache read","缓存读取")+" "+chosen.cacheReadPrice)} · {t("Price units not supplied by this response","本次目录响应未提供价格单位")}</small>}
        {chosen&&!rows.some(m=>m.id===chosen.id)&&<small role="alert">{t("This catalogue model is not compatible with the current role/input scope.","该目录模型不适用于当前角色或输入范围。")}</small>}
      </div>
    })}
  </>;
}