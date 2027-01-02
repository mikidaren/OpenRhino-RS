// Preview only fast analytic guide curves. The native command, not these samples,
// constructs the exact body on the current or custom construction plane.
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import {cplaneFromPoints,cplaneZAxis,cplanePointToWorld,dotPt,type CPlanePt as Pt,type CPlaneState} from "../viewport/cplane";
import type {ExactPointContextV2,ExactPointDraftV2,ExactPointInputV2} from "./exactPointCommandV2";
import type {InteractivePreview} from "../types/blueprint";
import {exactPrimitiveV2Command} from "./exactPrimitiveV2";

export type RoundSolidNameV2="Cylinder"|"Sphere"|"Cone";
type XYZ=Readonly<{x:number;y:number;z:number}>;
const sub=(a:Pt,b:Pt):Pt=>a.map((v,i)=>v-b[i]) as Pt;
const plus=(a:Pt,b:Pt,k=1):Pt=>a.map((v,i)=>v+b[i]*k) as Pt;
const cross=(a:Pt,b:Pt):Pt=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const normLen=(a:Pt)=>Math.hypot(a[0],a[1],a[2]);
const normalize=(a:Pt):Pt|undefined=>{
  const l=normLen(a);
  return Number.isFinite(l)&&l>1e-12?[a[0]/l,a[1]/l,a[2]/l]:undefined;
};
const finite=(p:Pt)=>p.every(Number.isFinite);
const xyz=([x,y,z]:Pt):XYZ=>({x:x===0?0:x,y:y===0?0:y,z:z===0?0:z});
const valid=(n:number)=>Number.isFinite(n)&&n>1e-12;

function ringEdges(
  guideLines:InteractivePreview["guideLines"],
  center:Pt,
  xAxis:Pt,
  yAxis:Pt,
  radius:number,
  segments=32,
){
  const point=(i:number)=>{
    const angle=(i/segments)*Math.PI*2;
    return plus(plus(center,xAxis,radius*Math.cos(angle)),yAxis,radius*Math.sin(angle));
  };
  let prev=point(0);
  for(let i=1;i<=segments;i++){
    const next=point(i);
    guideLines.push({from:prev,to:next});
    prev=next;
  }
}

/** Shared zero-lag analytic sphere wireframe preview (used by both Sphere and Sphere Diameter). */
export function buildSpherePreviewV2(
  center:Pt,
  radius:number,
  xAxis:Pt,
  yAxis:Pt,
  normal:Pt,
  anchor:Pt,
  units:MeasurementUnit,
  opts?:{diameter?:boolean;chordFrom?:Pt;chordTo?:Pt},
):InteractivePreview|null{
  if(!finite(center)||!finite(anchor)||!valid(radius))return null;
  const guideLines:InteractivePreview["guideLines"]=[];
  ringEdges(guideLines,center,xAxis,yAxis,radius);
  ringEdges(guideLines,center,xAxis,normal,radius);
  ringEdges(guideLines,center,yAxis,normal,radius);
  const k=Math.SQRT1_2;
  ringEdges(guideLines,plus(center,normal,radius*k),xAxis,yAxis,radius*k,24);
  ringEdges(guideLines,plus(center,normal,-radius*k),xAxis,yAxis,radius*k,24);
  if(opts?.chordFrom&&opts?.chordTo&&finite(opts.chordFrom)&&finite(opts.chordTo)){
    guideLines.push({from:opts.chordFrom,to:opts.chordTo,dashed:true});
  }
  const label=opts?.diameter
    ?"D "+formatMeasurement(radius*2,1,units)
    :"R "+formatMeasurement(radius,1,units);
  return {curves:[],meshes:[],markers:[],guideLines,dimensionLabel:label,dimensionAnchor:anchor};
}

/** Shared canonical Sphere command builder (used by both Sphere and Sphere Diameter). */
export function buildSphereCommandV2(
  id:string,
  center:Pt,
  radius:number,
  frame:Readonly<{x_axis:XYZ;y_axis:XYZ;normal:XYZ}>,
){
  return exactPrimitiveV2Command(
    {kind:"Sphere",radius},
    id,
    {origin:xyz(center),x_axis:{...frame.x_axis},y_axis:{...frame.y_axis},normal:{...frame.normal}},
  );
}

/** Build a right-handed orthonormal frame whose normal points along `axis`. */
function frameFromAxis(origin:Pt,axis:Pt,refX:Pt):{origin:Pt;xAxis:Pt;yAxis:Pt;normal:Pt}|undefined{
  const nz=normalize(axis);
  if(!nz)return;
  const d=dotPt(refX,nz);
  let xCand:Pt=sub(refX,[nz[0]*d,nz[1]*d,nz[2]*d]);
  if(normLen(xCand)<=1e-6){
    const fallback:Pt=Math.abs(nz[0])<0.9?[1,0,0]:[0,1,0];
    const fd=dotPt(fallback,nz);
    xCand=sub(fallback,[nz[0]*fd,nz[1]*fd,nz[2]*fd]);
  }
  const nx=normalize(xCand);
  if(!nx)return;
  const ny=normalize(cross(nz,nx));
  if(!ny)return;
  return {origin,xAxis:nx,yAxis:ny,normal:nz};
}

export function startRoundSolidV2(name:RoundSolidNameV2,raw:string,ctx:ExactPointContextV2):ExactPointDraftV2|undefined{
  const initialDiam=/^_?diameter$/i.test(raw.trim());
  if(raw.trim()&&!initialDiam||name==="Sphere"&&initialDiam)return;
  const {plane:defaultPlane,units,id}=ctx;
  const format=(v:number)=>formatMeasurement(v,1,units);

  function textPoint(activePlane:CPlaneState,n:Pt,s:string,previous?:Pt):Pt|undefined{
    const local=(o:Pt,u:number,v:number)=>cplanePointToWorld({...activePlane,origin:o},u,v);
    const prefix=/^[wr]/i.exec(s)?.[0].toLowerCase();
    const vals=s.slice(prefix?1:0).split(",").map(x=>parseModelLength(x.trim(),units));
    if(vals.some(x=>x===null||!Number.isFinite(x)))return;
    const [x,y,z]=vals as Pt;
    if(vals.length!==3&&vals.length!==2)return;
    if(prefix==="w")return vals.length===3?[x,y,z]:undefined;
    return plus(local(prefix==="r"?(previous??activePlane.origin):activePlane.origin,x,y),n,z??0);
  }

  function make(
    points:Pt[],
    diam=initialDiam,
    typedRadius?:number,
    activePlane:CPlaneState=defaultPlane,
    vertical=name==="Cylinder",
    basePts?:Pt[],
  ):ExactPointDraftV2{
    const n=cplaneZAxis(activePlane);
    const local=(o:Pt,u:number,v:number)=>cplanePointToWorld({...activePlane,origin:o},u,v);
    const isCone=name==="Cone";
    const isSphere=name==="Sphere";

    // Optional 3-point custom base plane sub-stage for Cone.
    if(basePts!==undefined){
      const bp=basePts;
      const prompt=bp.length===0?"Base plane origin:"
        :bp.length===1?"Base plane X-axis direction:"
        :"Base plane Y-axis point:";
      return {
        prompt,
        points:bp,
        options:{BasePlane:"Custom"},
        planePolicy:"free",
        pickConstraint:{kind:"cplane"},
        preview(p:Pt):InteractivePreview|null{
          if(!bp.length||!finite(p))return null;
          const guideLines:InteractivePreview["guideLines"]=[];
          if(bp.length>=1)guideLines.push({from:bp[0],to:p,dashed:bp.length===1});
          if(bp.length===2){
            guideLines.push({from:bp[0],to:bp[1]});
            guideLines.push({from:bp[1],to:p,dashed:true});
          }
          return {curves:[],meshes:[],markers:bp.map(q=>[...q]),guideLines};
        },
        step(input:ExactPointInputV2){
          const text=input.kind==="text"?input.text.trim():undefined;
          const p=input.kind==="point"?input.point:text?textPoint(activePlane,n,text,bp[bp.length-1]):undefined;
          if(!p||!finite(p))return {error:prompt};
          const nextBp=[...bp,[...p] as Pt];
          if(nextBp.length<3)return make(points,diam,typedRadius,activePlane,vertical,nextBp);
          const custom=cplaneFromPoints(nextBp[0],nextBp[1],nextBp[2]);
          if(!custom)return {error:"Choose three non-collinear points for the base plane."};
          return make([[...nextBp[0]]],diam,undefined,custom,vertical,undefined);
        },
      };
    }

    const [a,b]=points;
    const rad=(p:Pt)=>{
      const d=sub(p,a!);
      const span=isSphere?normLen(d):Math.hypot(dotPt(d,activePlane.xAxis),dotPt(d,activePlane.yAxis));
      return span/(diam?2:1);
    };
    const heightNormal=(p:Pt)=>dotPt(sub(p,a!),n);

    const prompt=!a
      ?"Center of "+name.toLowerCase()+":"
      :!b
        ?(diam?"Diameter:":"Radius:")
        :isCone&&!vertical
          ?"Apex point (3D) or signed height:"
          :"Height along construction plane normal:";

    const options:Record<string,string>={};
    if(!b&&!isSphere)options.Diameter=diam?"Yes":"No";
    if(!a&&isSphere)options.Diameter=diam?"Yes":"No";
    if(!a&&isCone)options.BasePlane=activePlane===defaultPlane?"CPlane":"Custom";
    if(b&&isCone)options.Vertical=vertical?"Yes":"No";

    function preview(p:Pt):InteractivePreview|null{
      if(!a||!finite(p))return null;
      const r=typedRadius??rad(b??p);
      if(!valid(r))return null;
      if(isSphere){
        const center=diam?plus(a,sub(p,a),0.5):a;
        return buildSpherePreviewV2(
          center,r,activePlane.xAxis,activePlane.yAxis,n,p,units,
          {diameter:diam,chordFrom:a,chordTo:p},
        );
      }
      const guideLines:InteractivePreview["guideLines"]=[];
      if(!b){
        ringEdges(guideLines,a,activePlane.xAxis,activePlane.yAxis,r);
        guideLines.push({from:a,to:p});
        return {
          curves:[],meshes:[],markers:[],guideLines,
          dimensionLabel:diam?"D "+format(r*2):"R "+format(r),
          dimensionAnchor:p,
        };
      }
      if(isCone&&!vertical){
        const vec=sub(p,a),h=normLen(vec);
        if(!Number.isFinite(h)||!valid(h))return null;
        const f=frameFromAxis(a,vec,activePlane.xAxis);
        if(!f)return null;
        ringEdges(guideLines,a,f.xAxis,f.yAxis,r);
        for(const [u,v] of [[1,0],[-1,0],[0,1],[0,-1]]){
          guideLines.push({from:plus(plus(a,f.xAxis,r*u),f.yAxis,r*v),to:p});
        }
        guideLines.push({from:a,to:p,dashed:true});
        return {
          curves:[],meshes:[],markers:[],guideLines,
          dimensionLabel:"R "+format(r)+" × H "+format(h),
          dimensionAnchor:p,
        };
      }
      const h=heightNormal(p);
      if(!Number.isFinite(h))return null;
      const end=plus(a,n,h);
      ringEdges(guideLines,a,activePlane.xAxis,activePlane.yAxis,r);
      if(name==="Cylinder")ringEdges(guideLines,end,activePlane.xAxis,activePlane.yAxis,r);
      for(const [u,v] of [[1,0],[-1,0],[0,1],[0,-1]]){
        guideLines.push({from:local(a,r*u,r*v),to:isCone?end:local(end,r*u,r*v)});
      }
      guideLines.push({from:a,to:end});
      return {
        curves:[],meshes:[],markers:[],guideLines,
        dimensionLabel:"R "+format(r)+" × H "+format(h),
        dimensionAnchor:p,
      };
    }

    const pickConstraint:ExactPointDraftV2["pickConstraint"]=b
      ?(isCone&&!vertical?{kind:"cplane"}:{kind:"surface-distance",basePoint:a!,axis:n})
      :{kind:"cplane"};

    const draft:ExactPointDraftV2={
      prompt,
      points,
      options,
      plane:activePlane!==defaultPlane?activePlane:undefined,
      planePolicy:isSphere||(isCone&&b&&!vertical)?"free":"plane",
      pickConstraint,
      preview,
      step(input:ExactPointInputV2){
        const text=input.kind==="text"?input.text.trim():undefined;
        if(text&&/^(?:_?diameter)(?:=(yes|no))?$/i.test(text)&&!b){
          return make(points,!/=no$/i.test(text),typedRadius,activePlane,vertical);
        }
        if(text&&isCone&&!a&&/^(?:_?baseplane|_?3point)(?:=(custom|cplane))?$/i.test(text)){
          if(/=cplane$/i.test(text))return make(points,diam,typedRadius,defaultPlane,vertical);
          return make(points,diam,typedRadius,activePlane,vertical,[]);
        }
        if(text&&isCone&&b&&/^(?:_?vertical)(?:=(yes|no))?$/i.test(text)){
          const nextVertical=/=no$/i.test(text)?false:/=yes$/i.test(text)?true:!vertical;
          return make(points,diam,typedRadius,activePlane,nextVertical);
        }
        let scalar:number|undefined;
        let p=input.kind==="point"?input.point:text?textPoint(activePlane,n,text,b??a):undefined;
        if(text&&!p&&a){
          const value=parseModelLength(text,units);
          if(value!==null&&Number.isFinite(value)){
            scalar=value;
            p=b?plus(a,n,value):plus(a,activePlane.xAxis,value);
          }
        }
        if(!p||!finite(p))return {error:prompt};
        if(!a)return make([[...p]],diam,undefined,activePlane,vertical);
        const radius=typedRadius??(scalar!==undefined&&!b?scalar/(diam?2:1):rad(b??p));
        if(!valid(radius))return {error:"Choose a nonzero radius or enter its length."};
        if(!b&&!isSphere)return make([a,[...p]],diam,radius,activePlane,vertical);
        if(isSphere){
          const center=diam?plus(a,sub(p,a),0.5):a;
          const command=buildSphereCommandV2(id,center,radius,{
            x_axis:xyz(activePlane.xAxis),y_axis:xyz(activePlane.yAxis),normal:xyz(n),
          });
          return command?{command}:{error:"Choose a valid size and construction plane."};
        }
        if(isCone&&!vertical&&scalar===undefined){
          const vec=sub(p,a),h=normLen(vec);
          if(!valid(h))return {error:"Choose a nonzero height or enter a signed length."};
          const aligned=dotPt(vec,n);
          const isParallel=Math.abs(Math.abs(aligned)-h)<=Math.max(1e-12,h*1e-12);
          if(isParallel){
            const reverse=aligned<0;
            const command=exactPrimitiveV2Command({kind:"Cone",radius,height:h},id,{
              origin:xyz(a),
              x_axis:xyz(activePlane.xAxis),
              y_axis:xyz(reverse?activePlane.yAxis.map(v=>-v) as Pt:activePlane.yAxis),
              normal:xyz(reverse?n.map(v=>-v) as Pt:n),
            });
            return command?{command}:{error:"Choose a valid size and construction plane."};
          }
          const f=frameFromAxis(a,vec,activePlane.xAxis);
          if(!f)return {error:"Choose a valid size and construction plane."};
          const command=exactPrimitiveV2Command({kind:"Cone",radius,height:h},id,{
            origin:xyz(a),x_axis:xyz(f.xAxis),y_axis:xyz(f.yAxis),normal:xyz(f.normal),
          });
          return command?{command}:{error:"Choose a valid size and construction plane."};
        }
        const h=b?scalar??heightNormal(p):0,reverse=h<0;
        if(b&&!valid(Math.abs(h)))return {error:"Choose a nonzero height or enter a signed length."};
        const command=exactPrimitiveV2Command({kind:name,radius,height:Math.abs(h)},id,{
          origin:xyz(a),
          x_axis:xyz(activePlane.xAxis),
          y_axis:xyz(reverse?activePlane.yAxis.map(v=>-v) as Pt:activePlane.yAxis),
          normal:xyz(reverse?n.map(v=>-v) as Pt:n),
        });
        return command?{command}:{error:"Choose a valid size and construction plane."};
      },
    };
    if(!isSphere&&b){
      draft.previewCommand=(point)=>{const next=draft.step({kind:"point",point});return "command" in next?next.command:undefined;};
    }
    return draft;
  }

  return make([]);
}
