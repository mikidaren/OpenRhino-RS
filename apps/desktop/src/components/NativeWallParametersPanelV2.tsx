import {useEffect,useState} from "react";
import type {BlueprintGraph,NativeWallThicknessBindingV1} from "../types/blueprint";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {applyWallThicknessV2,inspectWallControlV2,previewWallThicknessV2,type WallControlReadV2,type WallControlPreviewV2,type WallControlScopeV2} from "../app/nativeWallParameterBindingV2";
const key=(b:NativeWallThicknessBindingV1)=>b.definition+"/"+b.object;

export function NativeWallParametersPanelV2({nativeGraph,blueprint,changeBlueprint,scope,revision,zh}:{
  nativeGraph:KernelReadProjectionV2["documentGraph"];blueprint:BlueprintGraph;
  changeBlueprint(graph:BlueprintGraph):void;scope:WallControlScopeV2;revision?:number;zh:boolean;
}){
  const controls=blueprint.nativeWallControls??[], [selected,setSelected]=useState("");
  const [definition,setDefinition]=useState(""),[object,setObject]=useState(""),[axis,setAxis]=useState<"x"|"y">("y");
  const [read,setRead]=useState<WallControlReadV2>(),[target,setTarget]=useState(240),[busy,setBusy]=useState(false),[message,setMessage]=useState("");
  const [candidate,setCandidate]=useState<WallControlPreviewV2>();
  const [refresh,setRefresh]=useState(0),[expanded,setExpanded]=useState(false);
  const currentBinding=controls.find(c=>key(c)===selected)??controls[0];
  const graph=nativeGraph?.status==="ready"?nativeGraph:undefined;
  const memberRows=graph?.objects.filter(o=>o.owner.kind==="definition"&&o.owner.id===definition)??[];
  const label=(b:NativeWallThicknessBindingV1)=>graph?.objects.find(o=>o.id===b.object)?.name||b.object;
  useEffect(()=>{
    setRead(undefined);setCandidate(undefined);setMessage("");
    if(!expanded||!currentBinding||revision===undefined)return;
    let active=true;
    inspectWallControlV2(scope,{kind:"read",binding:currentBinding}).then(r=>{
      if(active){setRead(r);setTarget(r.state.thickness_mm);}
    },error=>{if(active)setMessage(String(error instanceof Error?error.message:error))});
    return()=>{active=false};
  },[expanded,currentBinding,scope,revision,refresh]);
  if(!controls.length&&!graph?.objects.some(o=>o.owner.kind==="definition"))return null;
  async function bind(){
    setBusy(true);setMessage("");
    try{
      const r=await inspectWallControlV2(scope,{kind:"bind",definition,object,axis});
      const binding=r.state.binding;
      changeBlueprint({...blueprint,nativeWallControls:[...controls.filter(c=>key(c)!==key(binding)),binding]});
      setSelected(key(binding));setRead(r);setTarget(r.state.thickness_mm);
    }catch(e){setMessage(e instanceof Error?e.message:String(e));}
    finally{setBusy(false);}
  }
  async function preview(){
    if(!read)return;setBusy(true);setMessage("");setCandidate(undefined);
    try{setCandidate(await previewWallThicknessV2(scope,read,target));}
    catch(e){setMessage(e instanceof Error?e.message:String(e));}
    finally{setBusy(false);}
  }
  async function apply(){
    if(!candidate||candidate.candidate.state.thickness_mm!==target)return;setBusy(true);setMessage("");
    try{await applyWallThicknessV2(scope,candidate);setCandidate(undefined);setRefresh(v=>v+1);}
    catch(e){setMessage(e instanceof Error?e.message:String(e));}
    finally{setBusy(false);}
  }
  return <details onToggle={e=>setExpanded(e.currentTarget.open)}>
    <summary>{zh?"原生参数关联 · 墙厚":"Native parameter links · wall thickness"} ({controls.length})</summary>
    <p>{zh?"适用于直接共享定义内的无洞矩形直墙。关联后保存工程；当前数值由实际原生墙体读取，不重新生成。":"For unperforated rectangular walls in direct shared definitions. Save after binding. Current values come from native geometry, not regeneration."}</p>
    {graph&&<div>
      <label>{zh?"图块定义":"Block definition"} <select value={definition} onChange={e=>{setDefinition(e.target.value);setObject("");}}>
        <option value="">{zh?"选择":"Choose"}</option>{graph.definitions.map(d=><option key={d.id} value={d.id}>{d.name||d.id}</option>)}
      </select></label>
      <label>{zh?"墙构件":"Wall member"} <select value={object} onChange={e=>setObject(e.target.value)}>
        <option value="">{zh?"选择":"Choose"}</option>{memberRows.map(o=><option key={o.id} value={o.id}>{o.name||o.id}</option>)}
      </select></label>
      <label>{zh?"本地厚度轴":"Local thickness axis"} <select value={axis} onChange={e=>setAxis(e.target.value as "x"|"y")}>
        <option value="x">X</option><option value="y">Y</option>
      </select></label>
      <button type="button" disabled={busy||!definition||!object} onClick={()=>void bind()}>{zh?"关联全部直接实例":"Bind all direct instances"}</button>
    </div>}
    <label>{zh?"已保存控制":"Saved control"} <select value={currentBinding?key(currentBinding):""} onChange={e=>setSelected(e.target.value)}>
      <option value="">{zh?"选择":"Choose"}</option>{controls.map(c=><option key={key(c)} value={key(c)}>{label(c)}</option>)}
    </select></label>
    {read&&<div>
      <p>{zh?"当前墙厚":"Current thickness"}: {read.state.thickness_mm} mm · {zh?"影响全部直接实例":"Affects all direct instances"}: {read.state.affected_instances.length}</p>
      <label>{zh?"目标墙厚 (mm)":"Target thickness (mm)"} <input type="number" value={Number.isFinite(target)?target:""} min={2} max={10000} step={2} onKeyDown={e=>e.stopPropagation()} onChange={e=>{setTarget(e.target.valueAsNumber);setCandidate(undefined);}}/></label>
      <input aria-label={zh?"调整墙厚":"Adjust wall thickness"} type="range" min={2} max={10000} step={2} value={Number.isFinite(target)?target:read.state.thickness_mm} onKeyDown={e=>e.stopPropagation()} onChange={e=>{setTarget(e.target.valueAsNumber);setCandidate(undefined);}}/>
      <button type="button" disabled={busy||!Number.isSafeInteger(target)||target<2||target>10000||target===read.state.thickness_mm} onClick={()=>void preview()}>{zh?"预览参数":"Preview parameter"}</button>
      {candidate&&candidate.candidate.state.thickness_mm===target&&<p role="status">{zh?"原生候选已校验（数值预览）：":"Native candidate checked (numeric preview):"} {candidate.base.state.thickness_mm} → {candidate.candidate.state.thickness_mm} mm · {candidate.candidate.state.affected_instances.length} {zh?"实例":"instances"}</p>}
      <button type="button" disabled={busy||!candidate||candidate.candidate.state.thickness_mm!==target} onClick={()=>void apply()}>{zh?"确认修改全部实例":"Apply to all instances"}</button>
    </div>}
    {message&&<p role="status">{message}</p>}
  </details>;
}