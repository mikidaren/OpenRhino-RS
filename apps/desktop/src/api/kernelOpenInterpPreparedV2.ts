type Point=Readonly<{x:number;y:number;z:number}>;
type Vector=[number,number,number];

export type ExactInterpolationTangentV2=Readonly<{type:"chord"}|{type:"direction";vector:Point}>;
export type ExactInterpolationOptionsV2=Readonly<{
  knotStyle?:"uniform"|"chord"|"sqrt_chord";
  startTangent?:ExactInterpolationTangentV2;
  endTangent?:ExactInterpolationTangentV2;
}>;
type Target=ExactInterpolationOptionsV2 & Readonly<{bodyId:string;points?:readonly Point[]}>;

const xyz=({x,y,z}:Point):Vector=>[x,y,z];
const sub=(a:Vector,b:Vector):Vector=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const length=([x,y,z]:Vector)=>Math.sqrt((x*x+y*y)+z*z);
const max=(q:Vector)=>Math.max(Math.abs(q[0]),Math.abs(q[1]),Math.abs(q[2]));
const scaleDown=(q:Vector,m:number):Vector=>[q[0]/m,q[1]/m,q[2]/m];
const chordLength=(q:Vector)=>{const m=max(q);return m===0?0:m*length(scaleDown(q,m));};
const samePoint=(q:Vector,pole:number[])=>q.every((x,i)=>x===pole[i]);

function matchesHandle(p:Vector,chord:Vector,t:ExactInterpolationTangentV2,sign:number,pole:number[]):boolean {
  const v=t.type==="chord"?chord:xyz(t.vector);
  const d=scaleDown(v,max(v)), inverse=1/length(d), h=sign*chordLength(chord)/3;
  return p.every((x,i)=>pole[i]===x+(d[i]*inverse)*h);
}

/** Evaluate the supplied net relative to the authored point, not world zero.
 * The 1 nm receipt tolerance is the same through-point contract as the Rust preparer. */
function matchesPoint(q:Vector,u:number,p:number,knots:number[],poles:number[][]):boolean {
  let span=p;
  while(u>=knots[span+1]&&span+1<poles.length)span++;
  const basis=[1];
  for(let j=1;j<=p;j++){
    let saved=0;
    for(let r=0;r<j;r++){
      const a=knots[span+r+1]-u,b=u-knots[span+r+1-j];
      const v=a+b===0?0:basis[r]/(a+b);
      basis[r]=saved+a*v;
      saved=b*v;
    }
    basis[j]=saved;
  }
  const local:Vector=[0,0,0];
  let total=0;
  basis.forEach((w,i)=>{
    const pole=poles[span-p+i];
    local.forEach((v,k)=>{local[k]=v+(pole[k]-q[k])*w;});
    total+=w;
  });
  const inv=1/total;
  return length([local[0]*inv,local[1]*inv,local[2]*inv])<=1e-9;
}

/** The generic transport has the typed feature and ID. The authoring
 * controller has the whole request and additionally binds its source fit. */
export function matchesOpenInterpPreparationV2(target:Target,command:Record<string,unknown>):boolean {
  const {degree,knots,controls,closed}=command;
  if(command.type!=="nurbs_curve"||command.id!==target.bodyId||closed!==false||
     (degree!==1&&degree!==2&&degree!==3)||
     !Array.isArray(knots)||!Array.isArray(controls)||controls.length<=degree||controls.length>66||
     knots.length!==controls.length+degree+1||
     !knots.every((k,i)=>i<=degree?k===0:i>=controls.length?k===1:k>0&&k<1&&k>=knots[i-1])||
     !controls.every(p=>Array.isArray(p)&&p.length===4&&p.every(Number.isFinite)&&p[3]===1))return false;
  if(!target.points)return true;
  const points=target.points.map(xyz), n=points.length, first=points[0], last=points[n-1];
  const {startTangent:start,endTangent:end,knotStyle="chord"}=target;
  const tangents=!!(start||end);
  if(n<2||n>64||degree!==(tangents?3:Math.min(3,n-1))||controls.length!==n+(tangents?2:0)||
     !samePoint(first,controls[0])||!samePoint(last,controls[controls.length-1])||
     (start&&!matchesHandle(first,sub(points[1],first),start,1,controls[1]))||
     (end&&!matchesHandle(last,sub(last,points[n-2]),end,-1,controls[controls.length-2])))return false;
  const params=[0];
  for(let i=1;i<n;i++){
    const chord=knotStyle==="uniform"?1:chordLength(sub(points[i],points[i-1]));
    params.push(params[i-1]+(knotStyle==="sqrt_chord"?Math.sqrt(chord):chord));
  }
  const total=params[n-1];
  params.forEach((s,i)=>{params[i]=s/total;});
  if(!params.every((u,i)=>i===0?u===0:u>params[i-1]))return false;
  const middle=knots.slice(degree+1,controls.length);
  if(!middle.every((k,i)=>k===(tangents?params[i+1]:
     params.slice(i+1,i+degree+1).reduce((a,b)=>a+b,0)/degree)))return false;
  return points.slice(1,-1).every((q,i)=>matchesPoint(q,params[i+1],degree,knots,controls));
}
