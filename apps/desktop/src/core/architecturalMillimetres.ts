type Point = [number, number, number];

// Same bound and encoding as the native whole-millimetre authoring protocol.
const MAX_MM = 2 ** 26;
export const isBoundedMillimetre = (n:number) => typeof n === "number" && Number.isSafeInteger(n) && Math.abs(n) <= MAX_MM;
export const millimetresToMetres = (p:Point):Point => [p[0]/1000,p[1]/1000,p[2]/1000];

export function canonicalMillimetrePoint(p:readonly [number,number,number]):Point|null {
  if (!Array.isArray(p) || p.length !== 3 || !p.every((v) => typeof v === "number" && Number.isFinite(v))) return null;
  const candidate:Point = [Math.round(p[0]*1000),Math.round(p[1]*1000),Math.round(p[2]*1000)];
  // Find a candidate, but never accept a snapped or epsilon-rounded coordinate.
  return candidate.every((n,i)=>isBoundedMillimetre(n) && n/1000===p[i]) ? candidate : null;
}

const mmLiteral = "([+-]?\\d+)(?:\\.0+)?\\s*mm";
const mmScalar = new RegExp(`^${mmLiteral}$`,"i");
const mmPair = new RegExp(`^${mmLiteral}(?:\\s*,\\s*|\\s+)${mmLiteral}$`,"i");

export function parseWholeMillimetres(raw:string):number|null {
  if (typeof raw !== "string") return null;
  const value=Number(mmScalar.exec(raw)?.[1]);
  return isBoundedMillimetre(value)?value:null;
}

export function parseWholeMillimetrePair(raw:string):[number,number]|null {
  if (typeof raw !== "string") return null;
  const match=mmPair.exec(raw);
  if(!match)return null;
  const x=Number(match[1]), y=Number(match[2]);
  return isBoundedMillimetre(x)&&isBoundedMillimetre(y)?[x,y]:null;
}

export function validMillimetreBox(origin:Point,size:Point):boolean {
  if (!Array.isArray(origin) || origin.length !== 3 || !Array.isArray(size) || size.length !== 3) return false;
  if (!origin.every((v) => typeof v === "number" && Number.isFinite(v)) || !size.every((v) => typeof v === "number" && Number.isFinite(v))) return false;
  return origin.every(isBoundedMillimetre) && size.every((n,i)=>n>0&&isBoundedMillimetre(n)&&isBoundedMillimetre(origin[i]!+n));
}

function boxFootprint(a:Point,b:Point,center:boolean) {
  const corner = (i:0|1)=>center ? a[i]-Math.abs(b[i]-a[i]) : Math.min(a[i],b[i]);
  const span = (i:0|1)=>Math.abs(b[i]-a[i])*(center?2:1);
  return {x:corner(0),y:corner(1),w:span(0),d:span(1)};
}

export function millimetreBoxOpposite(a:Point,width:number,depth:number,center:boolean):Point|null {
  if (!Array.isArray(a) || a.length !== 3 || !a.every(isBoundedMillimetre)) return null;
  if (!isBoundedMillimetre(width) || !isBoundedMillimetre(depth)) return null;
  if (width <= 0 || depth <= 0) return null;
  const opposite:Point=[a[0]+width,a[1]+depth,a[2]];
  if (!opposite.every(isBoundedMillimetre)) return null;
  const {x,y,w,d}=boxFootprint(a,opposite,center);
  // The z elevation is already certified; test the footprint alone.
  return validMillimetreBox([x,y,0],[w,d,1])?millimetresToMetres(opposite):null;
}

export function millimetreBoxBounds(
  base:Point,opposite:Point,topZ:number,center:boolean,
):{origin:Point;size:Point}|null {
  if (!Array.isArray(base) || base.length !== 3 || !base.every((v) => typeof v === "number" && Number.isFinite(v))) return null;
  if (!Array.isArray(opposite) || opposite.length !== 3 || !opposite.every((v) => typeof v === "number" && Number.isFinite(v))) return null;
  if (typeof topZ !== "number" || !Number.isFinite(topZ)) return null;
  const a=canonicalMillimetrePoint(base),b=canonicalMillimetrePoint(opposite),top=canonicalMillimetrePoint([0,0,topZ]);
  if(!a||!b||!top||a[2]!==b[2])return null;
  const {x,y,w,d}=boxFootprint(a,b,center);
  const origin:Point=[x,y,Math.min(a[2],top[2])],size:Point=[w,d,Math.abs(top[2]-a[2])];
  return validMillimetreBox(origin,size)?{origin,size}:null;
}