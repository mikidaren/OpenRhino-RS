import type {Block} from "./model";
import {annotationDimensionGeometry,type DraftingAnnotation} from "../viewport/drafting";
import {DEFAULT_DIMENSION_STYLE,dimensionChainLayout,type DimensionStyle} from "../viewport/dimensionStyle";
import type {Vec3} from "../types/blueprint";
export function DimensionSheetBlock({b,scale,annotations,style,zh}:{b:Block;scale:number;annotations?:readonly DraftingAnnotation[];style?:DimensionStyle;zh:boolean}){
  const annotation=annotations?.find(a=>a.id===b.dimensionId),geometry=annotation&&annotationDimensionGeometry(annotation);
  if(!geometry)return <text y="6" fontSize="3">{zh?"\u6807\u6ce8\u5df2\u5220\u9664":"Dimension no longer exists"}</text>;
  const settings=style??annotation.style??DEFAULT_DIMENSION_STYLE,s=b.scale??scale;
  const layout=dimensionChainLayout(geometry,settings,s/1000),{axis,side,baseline}=geometry;
  const xy=(p:Vec3)=>{const d={x:p.x-baseline.x,y:p.y-baseline.y,z:p.z-baseline.z};return [1000*(d.x*axis.x+d.y*axis.y+d.z*axis.z)/s,-1000*(d.x*side.x+d.y*side.y+d.z*side.z)/s];};
  const points=layout.segments.flatMap(([a,c])=>[xy(a),xy(c)]).concat(layout.labels.map(l=>xy(l.position)));
  const bounds=[Math.min(...points.map(p=>p[0])),Math.min(...points.map(p=>p[1])),Math.max(...points.map(p=>p[0])),Math.max(...points.map(p=>p[1]))];
  const dx=(b.w-bounds[0]-bounds[2])/2,dy=(b.h-7-bounds[1]-bounds[3])/2;
  return <><g transform={`translate(${dx} ${dy})`}>{layout.segments.map(([a,c],i)=>{const [x1,y1]=xy(a),[x2,y2]=xy(c);return <path key={i} d={`M ${x1} ${y1} L ${x2} ${y2}`} fill="none" stroke="#222" strokeWidth=".18"/>;})}
    {layout.labels.map((l,i)=>{const [x,y]=xy(l.position);return <text key={i} x={x} y={y+settings.textHeightMm*.35} textAnchor="middle" fontSize={settings.textHeightMm}>{l.text}</text>;})}</g>
    <text x="2" y={b.h-2} fontSize="3">{b.text} 1:{s}</text></>;
}
