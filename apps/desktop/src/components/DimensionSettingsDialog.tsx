import {useEffect,useState} from "react";
import {DEFAULT_DIMENSION_STYLE,formatDimension,sanitizeDimensionStyle,type DimensionStyle} from "../viewport/dimensionStyle";

type Props={open:boolean;style?:DimensionStyle;zh:boolean;apply:(style:DimensionStyle)=>void;close:()=>void};
const numeric=[
 ["textHeightMm","Text height (paper mm)","\u5b57\u9ad8\uff08\u7eb8\u9762 mm\uff09",.1,.1,100],
 ["markerSizeMm","Marker size (paper mm)","\u6807\u8bb0\u5927\u5c0f\uff08\u7eb8\u9762 mm\uff09",.1,.1,100],
 ["extensionGapMm","Witness gap (paper mm)","\u754c\u7ebf\u8d77\u70b9\u95f4\u8ddd\uff08\u7eb8\u9762 mm\uff09",.1,0,100],
 ["extensionOverrunMm","Witness overrun (paper mm)","\u754c\u7ebf\u8d85\u51fa\uff08\u7eb8\u9762 mm\uff09",.1,0,100],
 ["textOffsetMm","Text offset (paper mm)","\u6587\u5b57\u504f\u79fb\uff08\u7eb8\u9762 mm\uff09",.1,0,100],
 ["modelScale","Model annotation scale (1 : N)","\u6a21\u578b\u6807\u6ce8\u6bd4\u4f8b 1:N",1,1,100000],
] as const;
export default function DimensionSettingsDialog({open,style,zh,apply,close}:Props){
 const [draft,set]=useState<DimensionStyle>(()=>style??DEFAULT_DIMENSION_STYLE);
 useEffect(()=>{if(open)set(style??DEFAULT_DIMENSION_STYLE);},[open,style]);
 if(!open)return null;
 const t=(cn:string,en:string)=>zh?cn:en;
 const patch=(next:Partial<DimensionStyle>)=>set(old=>({...old,...next}));
 const label=(text:string,control:React.ReactNode)=><label style={{display:"flex",flexDirection:"column",gap:4}}>{text}{control}</label>;
 return <div role="dialog" aria-modal="true" aria-label={t("\u6807\u6ce8\u8bbe\u7f6e","Dimension settings")} onKeyDown={e=>{if(e.key==="Escape"){e.stopPropagation();close();}}}
   style={{position:"fixed",inset:0,zIndex:1500,background:"rgba(0,0,0,.45)",display:"grid",placeItems:"center"}}>
   <form onSubmit={e=>{e.preventDefault();const clean=sanitizeDimensionStyle(draft);if(clean)apply(clean);}} style={{width:"min(540px,92vw)",maxHeight:"90vh",overflow:"auto",padding:20,border:"1px solid #4c5969",borderRadius:8,background:"#20262f",color:"#f1f4f8"}}>
     <h2 style={{marginTop:0}}>{t("\u6807\u6ce8\u8bbe\u7f6e","Dimension settings")}</h2>
     <div style={{display:"grid",gridTemplateColumns:"1fr 1fr",gap:12}}>
       {label(t("\u663e\u793a\u5355\u4f4d","Display unit"),<select autoFocus value={draft.unit} onChange={e=>patch({unit:e.target.value as DimensionStyle["unit"]})}>{["mm","cm","m","in","ft"].map(unit=><option key={unit}>{unit}</option>)}</select>)}
       {label(t("\u5c0f\u6570\u4f4d\u6570","Decimal places"),<select value={draft.decimals} onChange={e=>patch({decimals:Number(e.target.value)})}>{Array.from({length:9},(_,i)=><option key={i}>{i}</option>)}</select>)}
       {numeric.map(([key,en,cn,step,min,max])=><label key={key} style={{display:"flex",flexDirection:"column",gap:4}}>{t(cn,en)}<input required type="number" step={step} min={min} max={max} value={Number.isFinite(draft[key])?draft[key]:""} onChange={e=>patch({[key]:e.target.valueAsNumber})}/></label>)}
       {label(t("\u7aef\u70b9\u6807\u8bb0","Linear marker"),<select value={draft.marker} onChange={e=>patch({marker:e.target.value as DimensionStyle["marker"]})}><option value="tick">{t("\u5efa\u7b51\u659c\u7ebf","Architectural tick")}</option><option value="arrow">{t("\u7bad\u5934","Arrow")}</option></select>)}
       <div><label><input type="checkbox" checked={draft.showUnits} onChange={e=>patch({showUnits:e.target.checked})}/>{t("\u663e\u793a\u5355\u4f4d\u540e\u7f00","Show unit suffix")}</label><br/><label><input type="checkbox" checked={draft.trailingZeros} onChange={e=>patch({trailingZeros:e.target.checked})}/>{t("\u4fdd\u7559\u672b\u5c3e\u96f6","Keep trailing zeros")}</label></div>
     </div>
     <p>{t("\u793a\u4f8b 1.2345 m\uff1a","Example 1.2345 m: ")}<strong>{formatDimension(1.2345,sanitizeDimensionStyle(draft)??DEFAULT_DIMENSION_STYLE)}</strong></p>
     <p style={{fontSize:12,opacity:.8}}>{t("\u4fdd\u5b58\u4e3a\u5f53\u524d\u9879\u76ee\u6837\u5f0f\uff1b\u6253\u5370\u5b57\u53f7\u4ee5\u7eb8\u9762\u6beb\u7c73\u8ba1\uff0c\u4e0d\u6539\u6a21\u578b\u5355\u4f4d\u3002","Saved as project style. Printed sizes are paper millimetres; model units are unchanged.")}</p>
     <footer style={{display:"flex",justifyContent:"flex-end",gap:8}}><button type="button" onClick={()=>set(DEFAULT_DIMENSION_STYLE)}>{t("\u6062\u590d\u9ed8\u8ba4","Defaults")}</button><button type="button" onClick={close}>{t("\u53d6\u6d88","Cancel")}</button><button type="submit">{t("\u5e94\u7528","Apply")}</button></footer>
   </form>
 </div>;
}
