import {useState} from "react";
import type {AppLanguage} from "../i18n";

export type AgentBudget={totalTokens:number;timeSeconds?:number;iterations?:number;maxOutputTokens?:number};
export type NativeTomoAIBudgetPolicy={maxTimeSeconds?:number;defaultTaskSeconds?:number;maxOutputTokens?:number;defaultOutputTokens?:number;maxReviewRounds?:number;defaultReviewRounds?:number;builderOutputLimit?:number;supervisorOutputLimit?:number;builderOutputLimitBasis?:string;builderContextCompactionTokens?:number};

export function NativeTomoAIBudgetSettings({settings,policy,professional,blocked,language,edit}:{settings:AgentBudget;policy?:NativeTomoAIBudgetPolicy;professional:boolean;blocked:boolean;language:AppLanguage;edit:(patch:Partial<AgentBudget>)=>void}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const maxTime=policy?.maxTimeSeconds??1800;
  const maxOutput=policy?.maxOutputTokens;
  const requested=settings.maxOutputTokens??policy?.defaultOutputTokens??maxOutput;
  const upper=requested!=null&&policy?.builderOutputLimit!=null?Math.min(requested,policy.builderOutputLimit,settings.totalTokens):undefined;
  const [drafts,setDrafts]=useState<Partial<Record<keyof AgentBudget,{raw:string;base:number}>>>({});
  const input=(key:keyof AgentBudget,label:string,value:number,limit?:number)=><label>{label}<input aria-label={key} type="number" min={1} max={limit} step={1} disabled={blocked} value={drafts[key]?.base===value?drafts[key]!.raw:String(value)} onChange={e=>{const raw=e.target.value;setDrafts(d=>({...d,[key]:{raw,base:value}}));const n=e.target.valueAsNumber;if(Number.isInteger(n)&&n>0&&(limit===undefined||n<=limit))edit({[key]:n});}} onBlur={()=>setDrafts(d=>{const next={...d};delete next[key];return next;})}/></label>;
  return <>
    {input("totalTokens",t("Total task tokens","任务总 Token"),settings.totalTokens,2000000)}
    {maxOutput!=null&&input("maxOutputTokens",t("Output tokens per request","单轮输出 Token 上限"),requested!,maxOutput)}
    {upper!=null&&<small>{t("Builder request upper bound","建模 Agent 实际请求上界")}: {upper.toLocaleString("en-US")} {t("(further limited by remaining task tokens and context)","（还受任务剩余 Token 和上下文限制）")}{policy?.builderOutputLimitBasis==="advertised_catalog_not_live_probe"?t(" · Published catalog, not a live capacity test"," · 官方目录声明，非实时容量实测"):policy?.builderOutputLimitBasis==="conservative_product_ceiling"?t(" · Product compatibility ceiling"," · 产品兼容上限"):""}</small>}
    {policy?.builderContextCompactionTokens!=null&&<small>{t("Estimated context compaction target","上下文压缩估算目标")}: {policy.builderContextCompactionTokens.toLocaleString("en-US")} Token</small>}
    {input("timeSeconds",t("Task time (seconds)","任务时间（秒）"),settings.timeSeconds??policy?.defaultTaskSeconds??1800,maxTime)}
    {professional&&requested!=null&&policy?.supervisorOutputLimit!=null&&<small>{t("Supervisor request upper bound","监督 Agent 请求上界")}: {Math.min(requested,policy.supervisorOutputLimit,settings.totalTokens).toLocaleString("en-US")} {t("(same shared task budget)","（共用任务总预算）")}</small>}
    {professional&&input("iterations",t("Supervisor review rounds","监督审查轮数"),settings.iterations??policy?.defaultReviewRounds??8,policy?.maxReviewRounds??8)}
  </>;
}
