import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

function count(n:number,one:string,many=one+"s"){return n+" "+(n===1?one:many);}

/** A revision-pinned native read, never the empty compatibility mesh arrays or drawn triangle count. */
export function exactProjectInventoryV2(view:KernelReadProjectionV2|undefined,zh=false):string {
  if(!view)return zh?"无法核实原生对象数量。":"Native inventory unavailable.";
  const bodies=view.caches.length+view.unavailable.filter(v=>v.kind==="body").length;
  const curves=(view.curveCaches?.length??0)+view.unavailable.filter(v=>v.kind==="curve").length;
  const points=view.pointCaches?.length??0;
  const roots=zh?`原生修订 ${view.revision}：根对象 ${bodies} 个体、${curves} 条曲线、${points} 个点`:
    `native revision ${view.revision}: root geometry: ${count(bodies,"body","bodies")}, ${count(curves,"curve")}, ${count(points,"point")}`;
  const graph=view.documentGraph;
  if(graph?.status!=="ready")return roots+(zh?"；无法核实图块和编组数量。":"; block and group counts unavailable.");
  const instances=graph.instances.filter(i=>i.owner.kind==="model").length;
  const members=graph.definitions.reduce((n,d)=>n+d.members.length,0);
  const note=graph.sourceOmissions.length?(zh?" 仅计已入档的原生内容，源档有未纳入项。":" Counts cover native records only; source data was omitted."):"";
  return roots+(zh?`；${instances} 个根图块实例，${graph.groups.length} 个组，${members} 个定义成员（不重复计入根对象）。`:
    `; ${count(instances,"root instance")}, ${count(graph.groups.length,"group")}, ${count(members,"definition member")} (not counted as roots).`)+note;
}
