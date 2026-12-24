// Preview only analytic guide curves. The native command, not these samples,
// constructs the exact body on the current construction plane.
import {formatMeasurement,parseModelLength} from "../core/measurement";
import {cplaneZAxis,cplanePointToWorld,dotPt,type CPlanePt as Pt} from "../viewport/cplane";
import type {ExactPointContextV2,ExactPointDraftV2,ExactPointInputV2} from "./exactPointCommandV2";
import type {InteractivePreview} from "../types/blueprint";
import {exactPrimitiveV2Command} from "./exactPrimitiveV2";

export type RoundSolidNameV2="Cylinder"|"Sphere"|"Cone";
const sub=(a:Pt,b:Pt):Pt=>a.map((v,i)=>v-b[i]) as Pt;
const plus=(a:Pt,b:Pt,k=1):Pt=>a.map((v,i)=>v+b[i]*k) as Pt;
const finite=(p:Pt)=>p.every(Number.isFinite);
const xyz=([x,y,z]:Pt)=>({x:x===0?0:x,y:y===0?0:y,z:z===0?0:z});
const valid=(n:number)=>Number.isFinite(n)&&n>1e-12;
export function startRoundSolidV2(name:RoundSolidNameV2,raw:string,ctx:ExactPointContextV2):ExactPointDraftV2|undefined{
  const diameter=/^_?diameter$/i.test(raw.trim());
  if(raw.trim()&&!diameter||name==="Sphere"&&diameter)return;
  const {plane,units,id}=ctx,n=cplaneZAxis(plane);
  const local=(o:Pt,u:number,v:number)=>cplanePointToWorld({...plane,origin:o},u,v);
  const format=(v:number)=>formatMeasurement(v,1,units);
  function textPoint(s:string,previous?:Pt):Pt|undefined{
    const prefix=/^[wr]/i.exec(s)?.[0].toLowerCase();
    const vals=s.slice(prefix?1:0).split(",").map(x=>parseModelLength(x.trim(),units));
    if(vals.some(x=>x===null||!Number.isFinite(x)))return;
    const [x,y,z]=vals as Pt;
    if(vals.length!==3&&vals.length!==2)return;
    if(prefix==="w")return vals.length===3?[x,y,z]:undefined;
    return plus(local(prefix==="r"?(previous??plane.origin):plane.origin,x,y),n,z??0);
  }
  function make(points:Pt[],diam=diameter,typedRadius?:number):ExactPointDraftV2{
    const [a,b]=points,rad=(p:Pt)=>name==="Sphere"||diam?Math.hypot(...sub(p,a!))/(diam?2:1):
      Math.hypot(dotPt(sub(p,a!),plane.xAxis),dotPt(sub(p,a!),plane.yAxis));
    const height=(p:Pt)=>dotPt(sub(p,a!),n);
    const prompt=!a?"Center of "+name.toLowerCase()+":":!b?(diam?"Diameter:":"Radius:"):"Height along construction plane normal:";
    function preview(p:Pt):InteractivePreview|null{
      if(!a||!finite(p))return null;
      const r=typedRadius??rad(b??p),h=b?height(p):0;
      if(!valid(r))return null;
      const guideLines:InteractivePreview["guideLines"]=[];
      const edge=(from:Pt,to:Pt)=>guideLines.push({from,to});
      const ring=(o:Pt,x:Pt,y:Pt)=>{
        const point=(i:number)=>plus(plus(o,x,r*Math.cos(i*Math.PI/16)),y,r*Math.sin(i*Math.PI/16));
        for(let i=0;i<32;i++)edge(point(i),point(i+1));
      };
      ring(a,plane.xAxis,plane.yAxis);
      if(name==="Sphere"){ring(a,plane.xAxis,n);ring(a,plane.yAxis,n);}
      else if(b&&Number.isFinite(h)){
        const end=plus(a,n,h);
        if(name==="Cylinder")ring(end,plane.xAxis,plane.yAxis);
        for(const [u,v] of [[1,0],[-1,0],[0,1],[0,-1]]){
          edge(local(a,r*u,r*v),name==="Cone"?end:local(end,r*u,r*v));
        }
        edge(a,end);
      }
      if(!b)edge(a,p);
      return {curves:[],meshes:[],markers:[],guideLines,dimensionLabel:b?"R "+format(r)+" × H "+format(h):(diam?"D "+format(r*2):"R "+format(r)),dimensionAnchor:p};
    }
    const draft:ExactPointDraftV2={prompt,points,options:b||name==="Sphere"?{}:{Diameter:diam?"Yes":"No"},planePolicy:name==="Sphere"?"free":"plane",
      pickConstraint:b?{kind:"surface-distance",basePoint:a!,axis:n}:{kind:"cplane"},preview,
      step(input:ExactPointInputV2){
        const text=input.kind==="text"?input.text.trim():undefined;
        if(text&&/^(?:_?diameter)(?:=(yes|no))?$/i.test(text)&&name!=="Sphere"&&!b)
          return make(points,!/=no$/i.test(text));
        let scalar:number|undefined;
        let p=input.kind==="point"?input.point:text?textPoint(text,b??a):undefined;
        if(text&&!p&&a){
          const value=parseModelLength(text,units);
          if(value!==null&&Number.isFinite(value)){scalar=value;p=b?plus(a,n,value):plus(a,plane.xAxis,value);}
        }
        if(!p||!finite(p))return {error:prompt};
        if(!a)return make([[...p]],diam);
        const radius=typedRadius??(scalar!==undefined&&!b?scalar/(diam?2:1):rad(b??p));
        if(!valid(radius))return {error:"Choose a nonzero radius or enter its length."};
        if(!b&&name!=="Sphere")return make([a,[...p]],diam,radius);
        const h=b?scalar??height(p):0,reverse=h<0;
        if(b&&!valid(Math.abs(h)))return {error:"Choose a nonzero height or enter a signed length."};
        const command=exactPrimitiveV2Command(name==="Sphere"?{kind:name,radius}:{kind:name,radius,height:Math.abs(h)},id,{
          origin:xyz(a),x_axis:xyz(plane.xAxis),y_axis:xyz(reverse?plane.yAxis.map(v=>-v) as Pt:plane.yAxis),
          normal:xyz(reverse?n.map(v=>-v) as Pt:n),
        });
        return command?{command}:{error:"Choose a valid size and construction plane."};
      }};
    if(name==="Sphere"&&a||b)draft.previewCommand=(point)=>{const next=draft.step({kind:"point",point});return "command" in next?next.command:undefined;};
    return draft;
  }
  return make([]);
}
