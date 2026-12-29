import {useEffect,useMemo,useState} from "react";
import type {DrawingController,DrawingPanelState} from "./useMake2dWorkbenchB1";
import {drawingViews,drawingUnits,type DrawingOptions} from "./make2dWorkbenchB1";
import type {NativeDrawing} from "./make2dDrawingRequestB1";

function ProjectedView({view}:{view:NativeDrawing["views"][number]}) {
  const {bounds,lines}=useMemo(()=>{
    let minX=Infinity,minY=Infinity,maxX=-Infinity,maxY=-Infinity;
    const order={hidden:0,visible:1,section:2};
    const rows=[...view.strokes].sort((a,b)=>order[a.layer]-order[b.layer]).map((s,i)=>{
      const points=s.points.map(([x,y])=>{
        minX=Math.min(minX,x);maxX=Math.max(maxX,x);minY=Math.min(minY,y);maxY=Math.max(maxY,y);
        return x+","+(-y);
      }).join(" ");
      return <polyline key={i} points={points} fill="none" vectorEffect="non-scaling-stroke" strokeWidth={s.layer==="section"?2:1}
        stroke={s.layer==="hidden"?"#848484":s.layer==="section"?"#98362b":"#25282c"} strokeDasharray={s.layer==="hidden"?"4 2":undefined}
        data-layer={s.layer} data-source-layer={s.sourceLayer??undefined}/>;
    });
    const w=maxX-minX,h=maxY-minY,pad=Math.max(w,h,0.001)*0.04;
    const box=Number.isFinite(w)?[minX-pad,-maxY-pad,w+2*pad,h+2*pad]:[0,0,1,1];
    return {bounds:box.join(" "),lines:rows};
  },[view]);
  return <figure style={{margin:0,minWidth:0}}><figcaption>{view.name}</figcaption>
    <svg role="img" aria-label={view.name} style={{width:"100%",height:112,background:"#fff"}} viewBox={bounds}>{lines}</svg></figure>;
}

export default function Make2dDrawingSheetB1({api,frame,zh}:{api:DrawingController;frame:DrawingPanelState;zh:boolean}) {
  const [opts,setOpts]=useState(frame.options);
  useEffect(()=>{setOpts(frame.options);},[frame.options]);
  const [scale,setScale]=useState(String(frame.options.scaleDenominator));
  useEffect(()=>{setScale(String(frame.options.scaleDenominator));},[frame.options.scaleDenominator]);
  const graph=api.graph();
  const objects=[...(graph?.groups??[]).map(g=>({id:g.id,label:(zh?"组":"Group")+" · "+g.name})),
    ...(graph?.instances??[]).filter(i=>i.owner.kind==="model"&&i.mode!=="hidden").map(i=>({id:i.id,label:(zh?"图块":"Block")+" · "+i.name}))];
  const generate=()=>{
    const den=Number(scale);if(!(den>0)||!Number.isFinite(den))return;
    void api.run({...opts,scaleDenominator:den,output:"drawing"});
  };
  useEffect(()=>{
    const key=(e:KeyboardEvent)=>{
      if(e.ctrlKey||e.metaKey||e.altKey||e.isComposing||e.repeat)return;
      const t=e.target as HTMLElement|null;
      if(e.key==="Escape"&&(!frame.drawing||t?.closest('[aria-label="Make2D drawing"]'))){e.preventDefault();e.stopImmediatePropagation();api.close();return;}
      if(!frame.drawing&&!frame.busy&&(e.key==="Enter"||e.key===" ")&&
        (!t?.closest("input,select,textarea,button,[contenteditable=true]")||(t?.matches(".command-bar__input")&&!(t as HTMLInputElement).value.trim()))){
        e.preventDefault();e.stopImmediatePropagation();generate();
      }
    };
    window.addEventListener("keydown",key,true);return ()=>window.removeEventListener("keydown",key,true);
  },[api,frame,opts,scale]);
  const change=<K extends keyof DrawingOptions>(k:K,v:DrawingOptions[K])=>setOpts(o=>({...o,[k]:v}));
  const dirty=opts!==frame.options||scale!==String(opts.scaleDenominator);
  return <section aria-label="Make2D drawing" style={{position:"absolute",top:38,right:8,zIndex:16,width:"min(390px, 90%)",maxHeight:"75%",overflow:"auto",
    background:"var(--surface, #fff)",color:"var(--text, #20232a)",border:"1px solid var(--border, #999)",padding:10}}>
    <div><strong>Make2D</strong> <button type="button" onClick={api.close} aria-label="Close Make2D">{zh?"关闭":"Close"}</button></div>
    <div style={{display:"flex",flexWrap:"wrap",gap:6,alignItems:"center"}}>
      <label>{zh?"视图":"View"} <select aria-label="Drawing view" value={opts.view} onChange={e=>change("view",e.target.value as DrawingOptions["view"])}>{drawingViews.map(v=><option key={v}>{v}</option>)}</select></label>
      <label>1:<input type="number" aria-label="Scale denominator" min="0.000001" step="any" value={scale} style={{width:60}} onChange={e=>setScale(e.target.value)}/></label>
      <label>{zh?"单位":"Unit"} <select value={opts.unit} onChange={e=>change("unit",e.target.value as DrawingOptions["unit"])}>{drawingUnits.map(v=><option key={v}>{v}</option>)}</select></label>
      <label><input type="checkbox" checked={opts.includeHidden} onChange={e=>change("includeHidden",e.target.checked)}/>{zh?"隐藏线":"Hidden lines"}</label>
      <label><input type="checkbox" checked={opts.includeTangents} onChange={e=>change("includeTangents",e.target.checked)}/>{zh?"切线":"Tangent edges"}</label>
      <label><input type="checkbox" checked={opts.keepSourceLayers} onChange={e=>change("keepSourceLayers",e.target.checked)}/>{zh?"源图层":"Source layers"}</label>
    </div>
    {objects.length>0&&<details><summary>{zh?"组及图块":"Groups and blocks"}</summary>{objects.map(row=><label key={row.id} style={{display:"block"}}>
      <input type="checkbox" checked={!!opts.extraIds?.includes(row.id)} onChange={e=>{const set=new Set(opts.extraIds);if(e.target.checked)set.add(row.id);else set.delete(row.id);change("extraIds",set.size?[...set]:undefined);}}/>{row.label}</label>)}</details>}
    {!frame.drawing&&!frame.busy&&!frame.error&&<p>{zh?"在模型中选取物件；不选则绘制全部可见物件。":"Select objects in the model, or leave the selection empty to draw all visible objects."}</p>}
    <div style={{display:"flex",gap:4,flexWrap:"wrap"}}>
      <button type="button" aria-label="Generate drawing" disabled={frame.busy||!(Number(scale)>0&&Number.isFinite(Number(scale)))} onClick={generate}>{zh?"生成线稿":"Generate drawing"}</button>
      {frame.drawing&&(["svg","dxf","pdf"] as const).map(fmt=><button type="button" key={fmt} disabled={dirty} aria-label={"Export "+fmt.toUpperCase()}
        onClick={()=>void api.run({...frame.options,output:fmt},frame.inputs)}>{zh?"导出":"Export"} {fmt.toUpperCase()}</button>)}
    </div>
    {frame.busy&&<span role="status">{zh?"计算消隐中…":"Computing hidden lines…"}</span>}
    {frame.error&&<p role="alert">{frame.error}</p>}
    {frame.drawing&&<>
      <p data-drawing-summary>{frame.drawing.summary.bodies} {zh?"个体":"bodies"} · {frame.drawing.summary.curves} {zh?"条曲线":"curves"} · {frame.drawing.summary.skipped} {zh?"项跳过":"skipped"}</p>
      <div style={{display:"grid",gridTemplateColumns:frame.drawing.views.length>1?"repeat(2,minmax(0,1fr))":"1fr",gap:4}}>
        {frame.drawing.views.map(v=><ProjectedView key={v.name} view={v}/>)}
      </div>
      <small>{zh?"实线：可见 · 虚线：隐藏 · 粗线：剖切":"Solid: visible · dashed: hidden · heavy: section"}</small>
      <p><small>{zh?"SVG/PDF 按图纸毫米与比例出图；DXF 保留所选模型单位。透视图的比例仅在相机目标平面成立。曲线由原生边和曲面生成矢量折线，不是解析圆弧。":
        "SVG/PDF use paper mm at scale; DXF keeps model units. Perspective scale applies at the camera target plane. Curves are vector polylines derived from native edges and surfaces, not analytic arcs."}</small></p>
    </>}
  </section>;
}
