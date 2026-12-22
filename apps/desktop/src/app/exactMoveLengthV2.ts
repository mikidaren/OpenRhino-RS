// Only explicit unit input needs rational arithmetic. Keep the typed decimal
// intact until a Rust protocol can represent the requested metres losslessly.
import type {MeasurementUnit} from "../core/measurement";
export type Length = readonly [bigint,bigint];
export type Vector = [Length,Length,Length];
const unitRatio:Record<MeasurementUnit,Length>={m:[1n,1n],mm:[1n,1000n],cm:[1n,100n],ft:[381n,1250n],in:[127n,5000n]};
function gcd(a:bigint,b:bigint){a=a<0n?-a:a;while(b){const r=a%b;a=b;b=r;}return a;}
function reduced(n:bigint,d:bigint):Length{const g=gcd(n,d);return [n/g,d/g];}
export function metricLiteral(raw:string,unit:MeasurementUnit):Length|null{
  const s=raw.trim();
  if(s.length>512)return null;
  const match=/^([+-]?)(\d+(?:\.\d*)?|\.\d+)(?:e([+-]?\d+))?\s*(mm|cm|m|ft|in)?$/i.exec(s);
  if(!match)return null;
  const digits=match[2]!, decimals=digits.includes(".")?digits.length-digits.indexOf(".")-1:0;
  const exponent=Number(match[3]??0)-decimals;
  if(Math.abs(exponent)>512)return null;
  const [n,d]=unitRatio[(match[4]?.toLowerCase() as MeasurementUnit)??unit];
  const coefficient=BigInt((match[1]??"")+digits.replace(".",""));
  return reduced(coefficient*n*10n**BigInt(Math.max(0,exponent)),d*10n**BigInt(Math.max(0,-exponent)));
}
const bits=new DataView(new ArrayBuffer(8));
export function binaryMetres(x:number):Length{
  bits.setFloat64(0,x);
  const b=bits.getBigUint64(0),e=Number((b>>52n)&2047n);
  const m=((b&0xfffffffffffffn)+(e?0x10000000000000n:0n))*(x<0?-1n:1n);
  const shift=Math.max(1,e)-1075;
  return reduced(m<<BigInt(Math.max(0,shift)),1n<<BigInt(Math.max(0,-shift)));
}
export function exactBinaryMetres([n,d]:Length):number|null{
  if(!n)return 0;
  if((d&(d-1n))!==0n)return null;
  // Strip powers of two before conversion (including subnormal cases).
  const zeros=(n&-n).toString(2).length-1, significand=n>>BigInt(zeros);
  if((significand<0n?-significand:significand).toString(2).length>53)return null;
  const shift=zeros-(d.toString(2).length-1);
  if(shift < -1074)return null;
  const x=Number(significand)*2**shift;
  return Number.isFinite(x)?x:null;
}
export const subtract=([n,d]:Length,[p,q]:Length):Length=>reduced(n*q-p*d,d*q);
export function wholeMm([n,d]:Length):number|null{
  if((n*1000n)%d)return null;
  const v=n*1000n/d;
  return v>=-67108864n&&v<=67108864n?Number(v):null;
}
function exactRoot(n:bigint){
  let r=1n<<BigInt(Math.ceil(n.toString(2).length/2));
  for(;;){const next=(r+n/r)>>1n;if(next>=r)return r*r===n?r:null;r=next;}
}
export function alongRay(direction:Vector,distance:Length):Vector|null{
  // A common denominator cancels during normalization. No angular tolerance:
  // an integer direction has a rational unit vector iff its norm is integral.
  const common=direction.reduce((a,[,d])=>a/gcd(a,d)*d,1n);
  const components=direction.map(([n,d])=>n*(common/d));
  const squared=components.reduce((a,c)=>a+c*c,0n);
  if(!squared)return null;
  const length=exactRoot(squared);
  return length?components.map(v=>reduced(v*distance[0],length*distance[1])) as Vector:null;
}
