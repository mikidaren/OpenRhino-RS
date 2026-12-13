/** Browser display surface for aligned closed rings. Interpolating bicubic
 * Hermite spans, NOT a B-Rep or a replacement for the ruled Loft Sections.
 * Parameters follow authored point/section order, not arc length. */
import { addPt, centroidPt, crossPt, dotPt, emptyMeshData, lengthPt, scalePt, subPt, type Pt } from "./math";

function span(a: Pt, b: Pt, da: Pt, db: Pt, t: number) {
  if (t===0) return {p:a,derivative:da};
  if (t===1) return {p:b,derivative:db};
  const d = subPt(b,a);
  const c = subPt(scalePt(d,3),addPt(scalePt(da,2),db));
  const k = subPt(addPt(da,db),scalePt(d,2));
  return {
    p: addPt(a, scalePt(addPt(da, scalePt(addPt(c,scalePt(k,t)),t)),t)),
    derivative: addPt(da, scalePt(addPt(scalePt(c,2),scalePt(k,3*t)),t)),
  };
}

export function smoothSectionLoft(input: readonly Pt[][], creaseColumns: readonly number[] = []) {
  const n = input[0]?.length ?? 0, last = input.length-1;
  if (n<3 || last<1 || n*input.length>100000 ||
      input.some(r=>r.length!==n || r.some(p=>p.length!==3 || !p.every(Number.isFinite)))) {
    throw Error("Expected finite aligned closed rings without a repeated endpoint");
  }
  const rows = input.map(r=>r.map((p):Pt=>[...p]));
  const hard = new Set(creaseColumns);
  if (creaseColumns.some(i=>!Number.isInteger(i) || i<0 || i>=n)) throw Error("Invalid crease column");
  const centers = rows.map(centroidPt);
  const axis = subPt(centers[last],centers[0]);
  let sign = 0;
  for (let j=0;j<=last;j++) {
    const row = rows[j];
    let area:Pt=[0,0,0];
    for (let i=0;i<n;i++) {
      const a=subPt(row[i],centers[j]), b=subPt(row[(i+1)%n],centers[j]);
      if (lengthPt(subPt(a,b))<1e-12) throw Error("Repeated ring vertex");
      area=addPt(area,crossPt(a,b));
    }
    const dir = dotPt(area,axis);
    if (!Number.isFinite(dir) || Math.abs(dir)<1e-12 || sign*dir<0) throw Error("Check ring orientation and loft axis");
    sign=Math.sign(dir);
  }

  // At a hard column choose incoming or outgoing one-sided derivatives.
  function at(u: number, v: number, incoming=false) {
    if (!Number.isFinite(u) || !Number.isFinite(v) || v<0 || v>1) throw Error("Invalid loft UV");
    let x=(u-Math.floor(u))*n;
    if (Math.abs(x-Math.round(x))<1e-10) x=Math.round(x);
    const i=Math.floor(x)-(incoming && Number.isInteger(x) ? 1 : 0);
    const y=v*last, j=Math.min(Math.floor(y),last-1);
    function across(row: Pt[]) {
      const a=row[(i+n)%n], b=row[(i+1)%n];
      const da=hard.has((i+n)%n) ? subPt(b,a) : scalePt(subPt(b,row[(i+n-1)%n]),0.5);
      const db=hard.has((i+1)%n) ? subPt(b,a) : scalePt(subPt(row[(i+2)%n],a),0.5);
      return span(a,b,da,db,x-i);
    }
    const a=across(rows[j]), b=across(rows[j+1]);
    const prev=j ? across(rows[j-1]) : a, next=j+1<last ? across(rows[j+2]) : b;
    function along(key: "p"|"derivative") {
      return span(a[key],b[key],scalePt(subPt(b[key],prev[key]),j ? 0.5 : 1),
        scalePt(subPt(next[key],a[key]),j+1<last ? 0.5 : 1),y-j);
    }
    const {p:point,derivative:dv}=along("p");
    const normal = crossPt(along("derivative").p,dv);
    const len=lengthPt(normal);
    if (!Number.isFinite(len) || len<1e-12) throw Error("Singular loft sample");
    return {point:[...point] as Pt,normal:scalePt(normal,sign/len)};
  }

  function mesh(around: number, along: number, cap = false) {
    const w=n*around, h=last*along;
    if (![around,along].every(k=>Number.isSafeInteger(k)&&k>0) || w*h>100000) throw Error("Invalid loft mesh budget");
    const result=emptyMeshData("Smooth section loft");
    const extra=new Map([...hard].map((k,i)=>[k*around,w+i]));
    const stride=w+extra.size;
    for (let r=0;r<=h;r++) {
      const emit=(column:number,left=false)=>{
        const q=at(column/w,r/h,left);
        result.positions.push(q.point);
        result.normals.push(q.normal);
      };
      for(let c=0;c<w;c++) emit(c);
      for(const c of extra.keys()) emit(c,true);
    }
    for(let r=0;r<h;r++) for(let c=0;c<w;c++) {
      const next=(c+1)%w;
      const a=r*stride+c,b=r*stride+(extra.get(next)??next);
      const d=a+stride,e=b+stride;
      if(sign>0) result.indices.push(a,b,e,a,e,d);
      else result.indices.push(a,e,b,a,d,e);
      const line=(x:number,y:number)=>result.edges.push(result.positions[x],result.positions[y]);
      if(!r) line(a,b);
      if(r===h-1) line(d,e);
      if(extra.has(c)) line(a,d);
    }
    // Hard cap rims: positions coincide but side and cap normals do not.
    if (cap) for (const r of [0,h]) {
      const rim=result.positions.slice(r*stride,r*stride+w);
      const center=centroidPt(rim);
      const offsets=rim.map(p=>subPt(p,center));
      const wedges=offsets.map((p,i)=>crossPt(p,offsets[(i+1)%w]));
      const area=wedges.reduce(addPt);
      const size=lengthPt(area);
      if (!Number.isFinite(size) || size<1e-12) throw Error("Degenerate cap");
      const unit=scalePt(area,1/size);
      if (offsets.some((p,i)=>Math.abs(dotPt(p,unit))>1e-8 || dotPt(wedges[i],unit)<=1e-12)) {
        throw Error("Cap needs a planar star-shaped rim; disable Cap");
      }
      const turn=wedges.reduce((sum,area,i)=>sum+Math.atan2(dotPt(area,unit),
        dotPt(offsets[i],offsets[(i+1)%w])),0);
      if (Math.abs(turn-2*Math.PI)>1e-7) throw Error("Cap rim winds more than once");
      const orientation=r ? sign : -sign;
      const base=result.positions.length;
      result.positions.push(center);
      for (const p of rim) result.positions.push([...p]);
      for (let i=0;i<=w;i++) result.normals.push(scalePt(unit,orientation));
      for (let i=0;i<w;i++) {
        const a=base+1+i,b=base+1+(i+1)%w;
        if (orientation>0) result.indices.push(base,a,b);
        else result.indices.push(base,b,a);
      }
    }
    return result;
  }
  return {at,mesh};
}
