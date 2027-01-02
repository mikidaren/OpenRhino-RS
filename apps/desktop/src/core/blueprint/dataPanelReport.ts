import type {BlueprintGraph,EvaluationResult,PinType,Vec3,Plane,BlueprintInterval} from "../../types/blueprint";
export const DATA_PANEL_KIND="output.data_panel";
export const DATA_REPORT_PORT="report";
export const DATA_PANEL_BODY_H=114;
const DATA_TYPES=["Float","Int","Bool","String","Vec3","Plane","Interval","FloatList","BoolList","Vec3List","FloatTree","BoolTree","Vec3Tree"] as const;
export const supportsDataPanelType=(type:PinType|undefined)=>DATA_TYPES.some(t=>t===type);
type ValueKind=typeof DATA_TYPES[number];
type Atom={kind:"Float";value:number}|{kind:"Int"|"String";value:string}|{kind:"Bool";value:boolean}|{kind:"Vec3";value:Vec3}|{kind:"Plane";value:Plane}|{kind:"Interval";value:BlueprintInterval};
type Row=Readonly<{path:readonly number[]|null;count:number;items:readonly Atom[]}>;
export type DataPanelReport=Readonly<{valueKind:ValueKind|null;totalItems:number;totalBranches:number;rows:readonly Row[];truncated:boolean}>;
export type DataPanelReceipt=Readonly<{node:string;report:DataPanelReport}>;
const record=(v:unknown):v is Record<string,unknown>=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const finite=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
const count=(v:unknown):v is number=>finite(v)&&Number.isSafeInteger(v)&&v>=0;
const xyz=(v:unknown):v is Vec3=>record(v)&&finite(v.x)&&finite(v.y)&&finite(v.z);
const plane=(v:unknown):v is Plane=>record(v)&&xyz(v.origin)&&xyz(v.x_axis)&&xyz(v.y_axis)&&xyz(v.normal);
const interval=(v:unknown):v is BlueprintInterval=>record(v)&&finite(v.start)&&finite(v.end);
function atom(v:unknown):Atom|undefined{
  if(!record(v))return;
  switch(v.kind){
    case "Float":return finite(v.value)?{kind:v.kind,value:v.value}:undefined;
    case "Int":return typeof v.value==="string"&&/^-?[0-9]{1,19}$/.test(v.value)?{kind:v.kind,value:v.value}:undefined;
    case "String":return typeof v.value==="string"&&Array.from(v.value).length<=256?{kind:v.kind,value:v.value}:undefined;
    case "Bool":return typeof v.value==="boolean"?{kind:v.kind,value:v.value}:undefined;
    case "Vec3":return xyz(v.value)?{kind:v.kind,value:v.value}:undefined;
    case "Plane":return plane(v.value)?{kind:v.kind,value:v.value}:undefined;
    case "Interval":return interval(v.value)?{kind:v.kind,value:v.value}:undefined;
  }
}
/** The panel is a read-only typed native receipt, not geometry or a second evaluator. */
export function readDataPanelReport(raw:unknown):DataPanelReport|undefined{
  if(!record(raw)||raw.kind!=="blueprint_data_panel"||raw.status!=="ready"||!record(raw.report))return;
  const r=raw.report,kind=r.valueKind;
  if(kind!==null&&!DATA_TYPES.some(t=>t===kind)||!count(r.totalItems)||!count(r.totalBranches)||typeof r.truncated!=="boolean"||!Array.isArray(r.rows)||r.rows.length>32)return;
  const rows:Row[]=[];let shown=0,known=0;
  for(const v of r.rows){
    if(!record(v)||!count(v.count)||!Array.isArray(v.items)||v.items.length>v.count)return;
    if(v.path!==null&&(!Array.isArray(v.path)||v.path.length>64||!v.path.every(x=>finite(x)&&Number.isInteger(x))))return;
    const items=v.items.map(atom);
    const base=typeof kind==="string"?kind.replace(/List$|Tree$/,""):null;
    if(items.some(x=>!x||x.kind!==base))return;
    shown+=items.length;known+=v.count;
    if(shown>128||known>r.totalItems)return;
    rows.push({path:v.path as number[]|null,count:v.count,items:items as Atom[]});
  }
  const tree=typeof kind==="string"&&kind.endsWith("Tree");
  if(tree?(rows.some(row=>row.path===null)||rows.length>r.totalBranches):(r.totalBranches!==0||rows.some(row=>row.path!==null)||rows.length>1))return;
  if(!r.truncated&&(shown!==r.totalItems||tree&&rows.length!==r.totalBranches))return;
  if(kind===null&&(r.totalItems!==0||rows.length!==0))return;
  return {valueKind:kind as ValueKind|null,totalItems:r.totalItems,totalBranches:r.totalBranches,rows,truncated:r.truncated};
}
const evaluated=new WeakMap<EvaluationResult,BlueprintGraph>();
export function associateDataPanelGraph(result:EvaluationResult,graph:BlueprintGraph){if(result.exactBlueprint?.dataPanelReports?.length)evaluated.set(result,graph);}
export function dataPanelGraph(result:EvaluationResult){return evaluated.get(result);}
const point=(v:Vec3)=>`(${v.x}, ${v.y}, ${v.z})`;
function value(a:Atom):string{
  switch(a.kind){
    case "Bool":return a.value?"True":"False";
    case "Vec3":return point(a.value);
    case "Plane":return `O${point(a.value.origin)} X${point(a.value.x_axis)} Y${point(a.value.y_axis)} N${point(a.value.normal)}`;
    case "Interval":return `[${a.value.start}, ${a.value.end}]`;
    default:return String(a.value);
  }
}
export function dataPanelPresentation(report:DataPanelReport|undefined,language:"en"|"zh-CN"){
  const zh=language==="zh-CN";
  if(!report)return {summary:zh?"等待原生求值":"Waiting for native evaluation",lines:[] as string[]};
  if(report.valueKind===null)return {summary:zh?"连接数据即可查看":"Connect data to inspect",lines:[] as string[]};
  const summary=zh?`${report.totalItems} 项${report.totalBranches?` · ${report.totalBranches} 分支`:""}${report.truncated?" · 已截断":""}`:`${report.totalItems} items${report.totalBranches?` · ${report.totalBranches} branches`:""}${report.truncated?" · truncated":""}`;
  const lines:string[]=[];
  for(const row of report.rows){
    if(row.path!==null)lines.push(`{${row.path.join(";")}} · ${row.count}`);
    if(!row.count)lines.push(zh?(row.path!==null?"空分支":"空列表"):(row.path!==null?"Empty branch":"Empty list"));
    row.items.forEach((a,i)=>lines.push(`${i}: ${value(a)}`));
    if(row.items.length<row.count)lines.push(zh?`… 另有 ${row.count-row.items.length} 项`:`… ${row.count-row.items.length} more items`);
  }
  if(report.truncated)lines.push(zh?"仅截断显示，原数据完整":"Display truncated; original data unchanged");
  return {summary,lines};
}
