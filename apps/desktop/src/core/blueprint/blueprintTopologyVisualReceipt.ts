import type {BlueprintTopologyItem,BlueprintTopologyMember,BlueprintTopologyVisual,PreviewTuple,PreviewXYZ} from "../../types/blueprintPreviewVisual";
/** Source-qualified visual geometry only. There is no session address, pick ID
 * or authored topology transaction in this wire shape. */
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
const id=(v:unknown):v is string=>typeof v==="string"&&v.length>0;
const counter=(v:unknown):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=0;
const finite=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
function xyz(v:unknown):PreviewXYZ|undefined{
  if(record(v)&&finite(v.x)&&finite(v.y)&&finite(v.z))return Object.freeze({x:v.x,y:v.y,z:v.z});
}
export function readBlueprintTopologyVisual(raw:Record<string,unknown>):BlueprintTopologyVisual|undefined{
  const topologyKind=raw.topologyKind;
  if((topologyKind!=="edge"&&topologyKind!=="face"&&topologyKind!=="vertex")||!Array.isArray(raw.members))return;
  const members:BlueprintTopologyMember[]=[],seen=new Set<string>();let positionCount=0;
  for(const m of raw.members){
    if(!record(m)||!id(m.sourceNode)||!id(m.sourcePort)||!counter(m.item)||!record(m.placement)||!Array.isArray(m.items)||!m.items.length)return;
    const key=JSON.stringify([m.sourceNode,m.sourcePort,m.item]);if(seen.has(key))return;seen.add(key);
    const origin=xyz(m.placement.origin),x=xyz(m.placement.x_axis),y=xyz(m.placement.y_axis),z=xyz(m.placement.normal);
    if(!origin||!x||!y||!z)return;
    const items:BlueprintTopologyItem[]=[],ids=new Set<string>();
    for(const i of m.items){
      if(!record(i)||!id(i.topologyId)||ids.has(i.topologyId)||!Array.isArray(i.positions)||!Array.isArray(i.indices))return;
      ids.add(i.topologyId);
      const count=i.positions.length;positionCount+=count;
      if(positionCount>350000)return;
      if(topologyKind==="vertex"?count!==1:topologyKind==="edge"?count<2:count<3)return;
      const positions:PreviewTuple[]=[];
      for(const p of i.positions){
        if(!Array.isArray(p)||p.length!==3||!p.every(finite))return;
        const [a,b,c]=p;
        const local=[a*x.x+b*y.x+c*z.x,a*x.y+b*y.y+c*z.y,a*x.z+b*y.z+c*z.z] as const;
        if(!local.every(v=>Number.isFinite(Math.fround(v))))return;
        positions.push(Object.freeze(local));
      }
      const indices:number[]=[];
      for(const n of i.indices){if(!counter(n)||n>=count)return;indices.push(n);}
      if(topologyKind==="face"?indices.length<3||indices.length%3!==0:indices.length!==0)return;
      items.push(Object.freeze({topologyId:i.topologyId,positions:Object.freeze(positions),indices:Object.freeze(indices)}));
    }
    members.push(Object.freeze({sourceNode:m.sourceNode,sourcePort:m.sourcePort,item:m.item,origin,items:Object.freeze(items)}));
  }
  return Object.freeze({kind:"topology",topologyKind,members:Object.freeze(members)});
}
