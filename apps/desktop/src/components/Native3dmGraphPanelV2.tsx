import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";

export function Native3dmGraphPanelV2({graph,zh}:{
  graph:KernelReadProjectionV2["documentGraph"];zh:boolean;
}){
  if(!graph)return null;
  const title=zh?"Rhino 原生文档":"Native Rhino document";
  if(graph.status==="unavailable")return <p role="status">{zh?
    "Rhino 文档关系已保存在 Rust；本次视图无法显示完整图块。" :
    "Rhino document relationships are stored in Rust; some block previews are unavailable."}</p>;
  // A layer-only authored graph is the ordinary Layer Manager, not a separate Rhino inspection.
  if(!graph.materials.length&&!graph.groups.length&&!graph.definitions.length&&!graph.instances.length&&!graph.sourceOmissions.length)return null;
  const labels=zh?["图层","材质","编组","图块定义","实例"]:["Layers","Materials","Groups","Block definitions","Instances"];
  const lists=[graph.layers,graph.materials,graph.groups,graph.definitions,graph.instances];
  return <details aria-label={title}>
    <summary>{title} · {graph.instances.length} {zh?"实例":"instances"}</summary>
    <p>{zh?"只读：关系和几何由 Rust 会话保存。":"Read-only. Relationships and geometry are owned by the Rust session."}</p>
    {graph.definitionViews.length<graph.objects.filter(row=>row.owner.kind==="definition").length&&
      <p role="status">{zh?"部分图块仅保存到文档，当前无视图预览。":"Some definitions are stored without a supported viewport preview."}</p>}
    {lists.map((rows,i)=><details key={labels[i]}><summary>{labels[i]} ({rows.length})</summary>
      <ul>{rows.slice(0,48).map(row=><li key={row.id}>{row.name||(zh?"未命名":"Unnamed")}</li>)}</ul>
      {rows.length>48&&<p>{zh?"另有":"Additional"} {rows.length-48}</p>}
    </details>)}
  </details>;
}
