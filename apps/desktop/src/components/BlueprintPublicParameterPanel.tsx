import {useEffect,useRef,useState,type ReactNode} from "react";
import {describeBlueprintParameters} from "../api/bridge";
import type {BlueprintGraph,BlueprintParameterControl,BlueprintParameterScalar,BlueprintParameterUnit,BlueprintPublicParameter,NodeInstance,NodeSpec,PinDef} from "../types/blueprint";
import {describeParameterSurface,editableParameterPins,readParameterSurface,hasAuthoredParameterFormulas,displayNumber,snapshotFormulaValues,type ParameterDescriptor,withPublicParameters} from "../core/blueprint/parameterSurface";

const units:BlueprintParameterUnit[]=["unitless","m","mm","deg","rad","ratio","percent"];
const scalar=(kind:BlueprintPublicParameter["pinType"],raw:string):BlueprintParameterScalar|undefined=>{
  if(kind==="String")return {kind,value:raw};
  if(kind==="Bool")return /^(true|false)$/i.test(raw.trim())?{kind,value:raw.trim().toLowerCase()==="true"}:undefined;
  const value=Number(raw);return raw.trim()&&Number.isFinite(value)&&(kind!=="Int"||Number.isSafeInteger(value))?{kind,value}:undefined;
};
const controls=(kind:BlueprintPublicParameter["pinType"]):BlueprintParameterControl[]=>kind==="Float"||kind==="Int"?["number","slider","enum"]:kind==="Bool"?["toggle","enum"]:["text","enum"];
function MetadataEditor({parameter:p,owningCluster,zh,onChange}:{parameter:ParameterDescriptor;owningCluster?:string;zh:boolean;onChange:(next:BlueprintPublicParameter)=>boolean|Promise<boolean|string>}){
  const [message,setMessage]=useState("");
  const [draft,setDraft]=useState(()=>({label:p.label,group:p.group??"",order:p.order?.toString()??"",scope:p.scope,control:p.control,storage:p.storageUnit??"unitless",display:p.displayUnit??p.storageUnit??"unitless",min:p.min?.toString()??"",max:p.max?.toString()??"",step:p.step?.toString()??"",formula:p.formula??"",options:p.options?.map(o=>`${o.label}=${String(o.value.value)}`).join("\n")??""}));
  const l=(en:string,cn:string)=>zh?cn:en,set=(key:keyof typeof draft,value:string)=>setDraft(d=>({...d,[key]:value}));
  const field=(key:"label"|"group"|"order"|"min"|"max"|"step",label:string)=><label>{label}<input value={draft[key]} onChange={e=>set(key,e.target.value)}/></label>;
  const isNum=p.pinType==="Float"||p.pinType==="Int";
  function apply(useCurrent=false){
    const {current,nodeKind,pinName,outsideRecommendedRange,currentInOptions,...base}=p;
    const {options:_,min:__,max:___,step:____,storageUnit:_____,displayUnit:______,defaultValue:_______,order:________,group:_________,scope:_scope,clusterId:_clusterId,formula:_formula,...identity}=base;
    const next:BlueprintPublicParameter={...identity,label:draft.label,scope:draft.scope,...(draft.scope==="cluster"&&owningCluster?{clusterId:owningCluster}:{}),control:draft.control, ...(draft.group?{group:draft.group}:{}),...(draft.order?{order:Number(draft.order)}:{}),...(isNum?{storageUnit:draft.storage,displayUnit:draft.display,...(draft.min?{min:Number(draft.min)}:{}),...(draft.max?{max:Number(draft.max)}:{}),...(draft.step?{step:Number(draft.step)}:{})}:{}),...(useCurrent?{defaultValue:current}:base.defaultValue?{defaultValue:base.defaultValue}:{})};
    if(draft.formula.trim()&&isNum&&(next.control==="number"||next.control==="slider"))next.formula=draft.formula;
    if(next.control==="enum"){
      next.options=[];
      for(const line of draft.options.split(/\r?\n/).filter(Boolean)){const at=line.indexOf("=");const value=at<0?undefined:scalar(p.pinType,line.slice(at+1));if(!value){setMessage(l("Each choice needs Label=Value.","每项需要 标签=值。"));return;}next.options.push({label:line.slice(0,at).trim(),value});}
    }
    const accepted=onChange(next); const result=(value:boolean|string)=>setMessage(value===true?"":typeof value==="string"?value:l("Check label, type, units, range or options.","请检查名称、类型、单位、范围或选项。")); if(accepted instanceof Promise) void accepted.then(result);else result(accepted);
  }
  return <details className="bp-public-metadata"><summary>{l("Edit definition","编辑定义")}</summary>
    <div className="bp-public-fields">{field("label",l("Label","名称"))}{field("group",l("Group","组"))}{field("order",l("Order","顺序"))}
      <label>{l("Scope","范围")}<select aria-label={l("Parameter scope","参数范围")} value={draft.scope} onChange={e=>set("scope",e.target.value)}><option value="global">{l("Global","全局")}</option>{owningCluster&&<option value="cluster">{l("Owning module","所属组件")}</option>}</select></label>
      <label>{l("Control","控件")}<select value={draft.control} onChange={e=>set("control",e.target.value)}>{controls(p.pinType).map(c=><option key={c}>{c}</option>)}</select></label>
      {isNum&&<><label>{l("Storage unit","存储单位")}<select value={draft.storage} onChange={e=>set("storage",e.target.value)}>{units.map(u=><option key={u}>{u}</option>)}</select></label><label>{l("Display unit","显示单位")}<select value={draft.display} onChange={e=>set("display",e.target.value)}>{units.map(u=><option key={u}>{u}</option>)}</select></label>{field("min",l("Recommended min","建议最小值"))}{field("max",l("Recommended max","建议最大值"))}{field("step",l("Recommended step","建议步长"))}</>}
      {isNum&&draft.control!=="enum"&&<label>{l("Formula (optional)","公式（可选）")}<input aria-label={l("Formula","公式")} value={draft.formula} onChange={e=>set("formula",e.target.value)} placeholder="2.8m + thickness"/><small>{l("Use stable parameter keys/IDs and explicit units; clear for literal.","使用稳定参数键/ID和明确单位；清空后恢复字面值。")}</small></label>}
      {draft.control==="enum"&&<label>{l("Choices (Label=Value, one per line)","选项（每行 标签=值）")}<textarea value={draft.options} onChange={e=>set("options",e.target.value)}/></label>}
    </div><small>{l("Stable key","稳定键")}: {p.key}</small><div className="bp-public-actions"><button type="button" className="bp-btn" onClick={()=>apply()}>{l("Apply definition","应用定义")}</button><button type="button" className="bp-btn" disabled={!!p.formula||!!draft.formula.trim()} onClick={()=>apply(true)}>{l("Set current as default","设当前值为默认值")}</button></div>{message&&<div role="status">{message}</div>}
  </details>;
}
export function BlueprintPublicParameterPanel({graph,catalog,selectedNode,clusterId,language,onGraphEdit,renderValue,allocate}:{graph:BlueprintGraph;catalog:readonly NodeSpec[];selectedNode?:NodeInstance;clusterId:string|null;language:"en"|"zh-CN";onGraphEdit:(graph:BlueprintGraph,expected:BlueprintGraph)=>boolean;renderValue:(p:ParameterDescriptor)=>ReactNode;allocate:()=>string}){
  const zh=language==="zh-CN",l=(en:string,cn:string)=>zh?cn:en;
  const latestGraph=useRef(graph);latestGraph.current=graph;
  const [native,setNative]=useState<{graph:BlueprintGraph;reply:Awaited<ReturnType<typeof describeBlueprintParameters>>}>();
  const [commitMessage,setCommitMessage]=useState("");
  const formulaGraph=hasAuthoredParameterFormulas(graph.parameterSurface);
  useEffect(()=>{
    if(!formulaGraph)return;
    let active=true;
    const timer=window.setTimeout(()=>{void describeBlueprintParameters(graph).then(reply=>{if(active)setNative({graph,reply});});},45);
    return()=>{active=false;window.clearTimeout(timer);};
  },[graph,formulaGraph]);
  const rawDescription=describeParameterSurface(graph,catalog),parsed=readParameterSurface(graph.parameterSurface);
  const nativeReply=native?.graph===graph?native.reply:undefined;
  const description=rawDescription.ok&&nativeReply?.ok?{...rawDescription,parameters:nativeReply.parameters}:rawDescription;
  const rows=parsed.ok?parsed.surface.parameters:[];
  const commit=(parameters:BlueprintPublicParameter[])=>{
    const source=graph,base=nativeReply?.ok?snapshotFormulaValues(graph,nativeReply.parameters):graph,next=withPublicParameters(base,parameters);
    if(!describeParameterSurface(next,catalog).ok)return false;
    if(!hasAuthoredParameterFormulas(next.parameterSurface)){const committed=onGraphEdit(next,source);setCommitMessage("");return committed;}
    return describeBlueprintParameters(next).then(reply=>{
      if(latestGraph.current!==source)return l("Graph changed; retry the edit.","图已变化，请重试。");
      if(!reply.ok){setCommitMessage(reply.error);return reply.error;}
      setCommitMessage("");return onGraphEdit(snapshotFormulaValues(next,reply.parameters),source);
    });
  };
  const spec=catalog.find(s=>s.kind===selectedNode?.kind),candidates=selectedNode&&spec?editableParameterPins(graph,selectedNode,spec):[];
  const expose=(pin:PinDef,current:BlueprintParameterScalar)=>{
    if(!selectedNode)return;
    const id=allocate();let key=selectedNode.id+"."+pin.id;const occupied=new Set(rows.flatMap(p=>[p.id,p.key]));for(let i=2;occupied.has(key)||key===id;i++)key=selectedNode.id+"."+pin.id+"."+i;
    const owner=graph.clusters?.find(c=>c.nodeIds.includes(selectedNode.id));
    commit([...rows,{id,key,label:(selectedNode.label??spec?.title??selectedNode.kind)+" · "+pin.name,scope:owner?"cluster":"global",...(owner?{clusterId:owner.id}:{}),target:{nodeId:selectedNode.id,paramKey:pin.id,pinDirection:pin.direction},pinType:current.kind,control:current.kind==="Bool"?"toggle":current.kind==="String"?"text":selectedNode.kind.endsWith("_slider")?"slider":"number",defaultValue:current}]);
  };
  if(!description.ok)return <section className="bp-public-panel" aria-label={l("Public parameters","公开参数")}><strong>{l("Public parameters unavailable","公开参数不可用")}</strong><span role="status">{description.error} {l("The original metadata and graph are preserved.","原始元数据和蓝图已保留。")}</span></section>;
  const sorted=(v:ParameterDescriptor[])=>v.sort((a,b)=>(a.group??"").localeCompare(b.group??"")||(a.order??0)-(b.order??0));
  const groups=[...(clusterId?[{id:clusterId,title:graph.clusters?.find(c=>c.id===clusterId)?.name??l("Module parameters","\u7ec4\u4ef6\u53c2\u6570"),values:sorted(description.parameters.filter(p=>p.scope==="cluster"&&p.clusterId===clusterId))}]:[]),{id:"global",title:l("Project parameters","\u9879\u76ee\u53c2\u6570"),values:sorted(description.parameters.filter(p=>p.scope==="global"))}];
  if(!description.parameters.length&&!candidates.length&&!clusterId)return null;
  return <section className="bp-public-panel" aria-label={l("Public parameters","公开参数")} onPointerDown={e=>e.stopPropagation()} onKeyDown={e=>e.stopPropagation()}>
    {commitMessage&&<div role="status">{commitMessage}</div>}{formulaGraph&&nativeReply?.ok===false&&<div role="status">{nativeReply.error}</div>}
    {groups.map(group=><div className={`bp-public-group${group.id===clusterId?" bp-public-group--module":""}`} data-module-parameters={group.id===clusterId?group.id:undefined} key={group.id}><strong>{group.title} · {group.values.length}</strong><div className="bp-public-grid">{group.values.map(p=><div key={p.id} className="bp-public-cell" data-parameter-id={p.id}>
      {p.group&&<small>{p.group}</small>}<label className="bp-public-label">{p.label}</label>{p.formula?<><output aria-label={p.label} title={p.formula}>{nativeReply?.ok&&typeof p.current.value==="number"?displayNumber(p.current.value,p):l("Formula pending/unavailable","公式待计算/不可用")}</output><small>{p.formula}</small></>:renderValue(p)}
      {(!p.formula||nativeReply?.ok)&&p.outsideRecommendedRange&&<small role="status">{l("Outside recommended range","超出建议范围")}</small>}
      <MetadataEditor key={JSON.stringify(rows.find(r=>r.id===p.id))} parameter={p} owningCluster={graph.clusters?.find(c=>c.nodeIds.includes(p.target.nodeId))?.id} zh={zh} onChange={next=>commit(rows.map(r=>r.id===p.id?next:r))}/>
      <button type="button" className="bp-btn" onClick={()=>commit(rows.filter(r=>r.id!==p.id))}>{l("Unexpose","取消公开")}</button>
    </div>)}</div></div>)}
    {selectedNode&&candidates.length>0&&<div className="bp-public-author"><strong>{l("Expose selected node parameters","公开所选节点参数")}</strong><div className="bp-public-actions">{candidates.map(({pin,current})=>{
      const existing=rows.find(p=>p.target.nodeId===selectedNode.id&&p.target.paramKey===pin.id);
      return <button key={pin.id} type="button" className="bp-btn" onClick={()=>existing?commit(rows.filter(p=>p.id!==existing.id)):expose(pin,current)}>{existing?l("Unexpose","取消公开"):l("Expose","公开")} · {pin.name}</button>;
    })}</div></div>}
  </section>;
}
