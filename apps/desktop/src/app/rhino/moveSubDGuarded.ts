import {parseModelLength, type MeasurementUnit} from "../../core/measurement";
import {subdivisionEdgeKey as key, type SubDCage} from "../../core/geometry/subdKey";
import {classifySubDEdges} from "../../core/geometry/subdEdgeTypes";
import {seamCurves} from "../../core/geometry/subdSeams";
import type {SubObjectSelection as Pick,TriMeshData} from "../../types/blueprint";
import {stageComponentTransform} from "../subdComponentTransform";
import {refreshSubD} from "./refreshSubD";

type Edge = [number,number];

function guardMotion(raw:string, unit:MeasurementUnit, zh:boolean) {
  const bad = ():never => { throw Error((zh ? "点选示例：MoveSubDGuarded Delta=0,0,450mm。零基编号示例：" : "Pick: MoveSubDGuarded Delta=0,0,450mm. Zero-based example: ")+
    "MoveSubDGuarded Edge=284:303 Protect=304..322 Delta=0,0,450mm [Tolerance=1e-8m] [CheckOnly=Yes]"); };
  const fields=new Map<string,string>();
  for(const token of raw.trim().replace(/\s*=\s*/g,"=").split(/\s+/)){
    const match=/^(edge|protect|delta|tolerance|checkonly)=([^=]+)$/i.exec(token);
    if(!match || fields.has(match[1].toLowerCase())) return bad();
    fields.set(match[1].toLowerCase(),match[2]);
  }
  const delta=(fields.get("delta")??"").split(",").map(v=>parseModelLength(v,unit));
  const tolerance=parseModelLength(fields.get("tolerance")??"1e-8m",unit);
  const check=fields.get("checkonly")??"no";
  if(delta.length!==3 || delta.includes(null) || delta.every(v=>v===0) ||
      tolerance===null || tolerance<0 || !/^(yes|no)$/i.test(check)) return bad();
  return {fields,bad,translate:delta as [number,number,number],tolerance,checkOnly:check.toLowerCase()==="yes"};
}

function parse(raw:string, unit:MeasurementUnit, zh:boolean) {
  const {fields,bad,translate,tolerance,checkOnly}=guardMotion(raw,unit,zh);
  const pair=fields.get("edge")??"", path=fields.get("protect")??"";
  if(!/^\d+:\d+$/.test(pair)) return bad();
  const edge=pair.split(":").map(Number) as Edge;
  if(!edge.every(Number.isSafeInteger)) return bad();
  const range=/^(\d+)\.\.(\d+)$/.exec(path);
  let vertices:number[];
  if(range){
    const start=Number(range[1]), end=Number(range[2]);
    if(!Number.isSafeInteger(start) || !Number.isSafeInteger(end)) return bad();
    const span=end-start;
    if(!Number.isSafeInteger(span) || !span || Math.abs(span)>4096) return bad();
    vertices=Array.from({length:Math.abs(span)+1},(_,i)=>start+i*Math.sign(span));
  } else {
    if(!/^\d+(?::\d+)+$/.test(path)) return bad();
    vertices=path.split(":").map(Number);
  }
  if(vertices.length>4097 || !vertices.every(Number.isSafeInteger) || new Set(vertices).size!==vertices.length) return bad();
  const edges:Edge[]=vertices.slice(1).map((v,i)=>[vertices[i],v]);
  return {edge,edges,translate,tolerance,checkOnly};
}

/** One standalone owner. The caller checks document and selection identity.
 * No association or geometric edit survives a failed or check-only request. */
export function moveSubDGuarded(raw:string, cage:SubDCage, mesh:TriMeshData, units:MeasurementUnit, zh:boolean){
  const {edge,edges,translate,tolerance,checkOnly}=parse(raw,units,zh);
  const id=mesh.id, cages=new Map([[id,cage]]);
  const topology=classifySubDEdges([id],cages);
  if(!topology.ok) throw Error(zh?"控制笼拓扑无效。":topology.error);
  const boundary=new Set(topology.edges.filter(e=>e.type==="Boundary").map(e=>key(...e.vertices)));
  if(edges.some(e=>!boundary.has(key(...e))))
    throw Error(zh?"Protect 必须是同一控制笼的连续裸边。":"Protect must be a continuous naked edge chain on this cage.");

  const rebuild=(source:SubDCage)=>refreshSubD([mesh],[],[id],()=>source)[0];
  const current=rebuild(cage);
  const stale=(a:TriMeshData["positions"],b:TriMeshData["positions"])=>a.length!==b.length || a.some(([x,y,z],i)=>{
    const p=b[i];
    return !p || !(Math.hypot(x-p[0],y-p[1],z-p[2])<=1e-9);
  });
  if(current.indices.length!==mesh.indices.length || current.indices.some((v,i)=>v!==mesh.indices[i]) ||
     stale(current.positions,mesh.positions) || stale(current.edges,mesh.edges)) throw Error(zh?"显示缓存与控制笼不一致。先运行 RefreshSubD。":"Stale display. Run RefreshSubD first.");

  const edit=stageComponentTransform(cages,[{meshId:id,controlComponent:{kind:"edge",vertices:edge}}],
    new Set([id]),{translate});
  if(!edit.ok || edit.changed!==2) throw Error(zh?"请选择可移动的有效控制边。":"Select a valid movable control edge.");
  const moved=edit.nextCages.get(id)!;
  const trace=(source:SubDCage)=>seamCurves(source,edges).flatMap(({points},i)=>{
    // seamCurves returns canonical low-to-high order. Preserve the requested direction.
    if(edges[i][0]>edges[i][1]) points.reverse();
    return points.slice(i?1:0);
  });
  const before=trace(cage), after=trace(moved);
  let max=0;
  if(!before.length || before.length!==after.length) throw Error(zh?"边界采样不匹配。":"Boundary samples changed.");
  before.forEach((p,i)=>{
    const q=after[i];
    max=Math.max(max,Math.hypot(p.x-q.x,p.y-q.y,p.z-q.z));
  });
  if(!Number.isFinite(max)) throw Error(zh?"偏差超出有效范围。":"Invalid displacement.");
  const next=!checkOnly && max<=tolerance ? {mesh:rebuild(moved),cage:moved} : undefined;
  return {max,tolerance,samples:before.length,next};
}

/** Pending picks only. The command rechecks the live document and evaluates
 * the exact same ordered control chain as the numbered syntax on Enter. */
export class GuardedEdgePick {
  readonly kind="edge";
  items:Pick[]=[];
  private readonly boundary=new Map<string,boolean>();
  private path:number[]=[];
  private moving="";
  constructor(readonly id:string,readonly cage:SubDCage,private raw:string,unit:MeasurementUnit,
    private zh:boolean,private submit:(raw:string)=>void){
    const {fields,bad}=guardMotion(raw,unit,zh);
    if(fields.has("edge")||fields.has("protect")) bad();
    const topology=classifySubDEdges([id],new Map([[id,cage]]));
    if(!topology.ok) throw Error(zh?"控制笼无效。":topology.error);
    for(const e of topology.edges) this.boundary.set(key(...e.vertices),e.type==="Boundary");
  }
  get prompt(){
    if(!this.items.length) return this.zh?"点选一条要移动的控制边。Esc 取消。":"Pick one control edge to move. Esc cancels.";
    if(!this.path.length) return this.zh?"青色为移边。再点选同一物体上要保护的第一条裸边。":"Moving edge in cyan. Pick the first naked edge to protect on the same object.";
    const n=this.path.length-1;
    return this.zh?`已选 ${n} 条保护边。沿末端继续点选，Enter 确认，退格撤回，Esc 取消。`:
      `${n} protected. Continue from the end, Enter accepts, Backspace removes last, Esc cancels.`;
  }
  pick(item:Pick|null){
    const c=item?.controlComponent;
    if(!item || item.meshId!==this.id || c?.kind!=="edge" || !this.boundary.has(key(...c.vertices)))
      throw Error(this.zh?"必须点选同一物体的控制边。":"Pick a control edge on the same object.");
    const [a,b]=c.vertices, k=key(a,b);
    if(!this.items.length) this.moving=k;
    else {
      const invalid=()=>{throw Error(this.zh?"保护边须为另一条连续、不重复的开放裸边链。":"Protect a distinct continuous open chain of naked edges.");};
      if(k===this.moving || !this.boundary.get(k) || this.path.length>=4097) invalid();
      if(!this.path.length) this.path=[a,b];
      else {
        if(this.path.length===2 && (this.path[0]===a || this.path[0]===b)) this.path.reverse();
        const end=this.path[this.path.length-1], next=a===end?b:a;
        if((a!==end && b!==end) || this.path.includes(next)) invalid();
        this.path.push(next);
      }
    }
    this.items=[...this.items,{...item,chainSeed:this.items.length===0}];
  }
  back(){
    this.items=this.items.slice(0,-1);
    if(this.items.length<2) this.path=[];
    else this.path.pop();
  }
  accept(){
    const edge=this.items[0]?.controlComponent;
    if(edge?.kind!=="edge" || this.path.length<2)
      throw Error(this.zh?"需要移边和保护边。":"Both a moving edge and a protected chain are required.");
    this.submit(this.raw+" Edge="+edge.vertices.join(":")+" Protect="+this.path.join(":"));
  }
}
