import type { CanonicalPlane,CanonicalRequest } from "../../api/canonicalKernel";
type CreateBoxRequest=Extract<CanonicalRequest,{op:"createBox"}>;
/** Metres; local frame origin is at the bottom face centre. */
export type CanonicalBoxInput=Readonly<{dims:CreateBoxRequest["dims"];placement:CanonicalPlane}>;

export function centeredCanonicalBox(dims:CanonicalBoxInput["dims"],center:[number,number,number]=[0,0,0]):CanonicalBoxInput {
  const [x,y,z]=center;
  return {dims,placement:{origin:{x,y,z:z-dims[2]/2},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}};
}

const numeric=/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i;
const number=(s:string)=>numeric.test(s) && Number.isFinite(Number(s)) ? Number(s) : null;

/** First exact ordinary Box slice: three named metre dimensions and
 * optional world-space geometric center. Do not reinterpret omitted,
 * ambiguous or partial arguments as an old mesh macro. */
export function parseExplicitCanonicalBox(raw:string):CanonicalBoxInput|null {
  const options=new Map<string,string>();
  let rest=raw.trim();
  while(rest){
    const match=/^(width|depth|height|center)\s*=\s*(\S+)(?:\s+|$)/i.exec(rest);
    if(!match || options.has(match[1].toLowerCase())) return null;
    options.set(match[1].toLowerCase(),match[2]);
    rest=rest.slice(match[0].length);
  }
  const [w,d,h]=["width","depth","height"].map(k=>number(options.get(k)??""));
  if(w===null||d===null||h===null||w<=0||d<=0||h<=0) return null;
  const rawCenter=options.get("center");
  if(!rawCenter) return centeredCanonicalBox([w,d,h]);
  const values=rawCenter.split(",").map(number);
  const [x,y,z]=values;
  if(values.length!==3 || x===null || y===null || z===null) return null;
  return centeredCanonicalBox([w,d,h],[x,y,z]);
}
