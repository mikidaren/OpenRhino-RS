import type {DraftingAnnotation} from "../viewport/drafting";
import type {SessionStepOutcome} from "../rhino/interactive";
import {DEFAULT_DIMENSION_STYLE,type DimensionStyle} from "../viewport/dimensionStyle";
const vec=(p:readonly number[])=>({x:p[0],y:p[1],z:p[2]});

/** The same auxiliary annotation entity is stored by both ordinary and native
 * host documents, in one transactional metadata patch. */
export function createDimensionAnnotation(action:NonNullable<SessionStepOutcome["createAction"]>,id:string,style:DimensionStyle=DEFAULT_DIMENSION_STYLE):DraftingAnnotation|undefined {
  const geometry=action.dimensionGeometry;
  if(action.kind==="dim_chain")return geometry?{id,kind:"dim_chain",...geometry,style}:undefined;
  if(action.kind!=="dim"&&action.kind!=="dim_aligned")return;
  const p1=action.points[0],p2=action.points[1];if(!p1||!p2)return;
  if(geometry)return {id,kind:action.kind==="dim_aligned"?"dim_aligned":"dim_linear",p1:geometry.points[0],p2:geometry.points[1],gap:0,
    axis:geometry.axis,side:geometry.side,baseline:geometry.baseline,style};
  // Existing two-point Enter behavior keeps its default placement without
  // manufacturing a third click for the continuous chain.
  const p3=action.points[2]??p2;
  const gap=Math.max(.5,Math.hypot(...p3.map((x,i)=>x-(p1[i]+p2[i])/2)));
  return {id,kind:action.kind==="dim_aligned"?"dim_aligned":"dim_linear",p1:vec(p1),p2:vec(p2),gap,style};
}
