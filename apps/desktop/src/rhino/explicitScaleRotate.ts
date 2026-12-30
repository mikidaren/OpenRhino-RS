type Point=[number,number,number];
type TransformName="Scale"|"Rotate";
const decimal=/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
const centerKeys=new Set(["center","centre","point","base","origin"]);
const valueKeys={Scale:new Set(["factor","scale","scalefactor"]),Rotate:new Set(["angle","angledeg","degrees"])};
type Result={value:number;pivot:Point;rotateDeg?:Point;copy?:boolean};

function point(text:string):Point|null {
  const parts=text.replace(/^\((.*)\)$/,"$1").split(","), v=parts.map(Number);
  return parts.length===3 && parts.every(p=>decimal.test(p)) && v.every(Number.isFinite) ? v as Point : null;
}

/** Explicit operations cannot use populated catalog defaults for their required scalar. */
export function explicitScaleRotate(name:TransformName,raw:string):Result|null {
  if (typeof raw !== "string") return null;
  let value:number|undefined,pivot:Point|undefined,axis:Point|undefined,copy=false,sawCopy=false;
  const tokens=raw.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/);
  for(const token of tokens) {
    if (!token) continue;
    const eq=token.indexOf("=");
    const key=eq<0 ? undefined : token.slice(0,eq).toLowerCase();
    const text=eq<0 ? token : token.slice(eq+1);
    if (key==="copy") {
      if (sawCopy || !/^(yes|no|true|false|1|0)$/i.test(text)) return null;
      sawCopy=true;
      copy=/^(yes|true|1)$/i.test(text);
    } else if (key===undefined ? !text.includes(",") : valueKeys[name].has(key)) {
      const n=Number(text);
      if(value!==undefined || !decimal.test(text) || !Number.isFinite(n) || (name==="Scale" && n===0)) return null;
      value=n;
    } else if (key===undefined ? !pivot : centerKeys.has(key)) {
      const p=point(text);
      if(pivot || !p) return null;
      pivot=p;
    } else if(name==="Rotate" && (key===undefined || key==="axis" || key==="direction")) {
      const a=point(text);
      if(axis || !a || a.filter(n=>n!==0).length!==1) return null;
      axis=a;
    } else return null;
  }
  if (value===undefined) return null;
  const result:Result={value,pivot:pivot??[0,0,0],...(copy?{copy:true}:{})};
  if(name==="Rotate") result.rotateDeg=(axis??[0,0,1]).map(n=>Math.sign(n)*value!) as Point;
  return result;
}

export function scaleRotateUsage(name:TransformName,zh:boolean) {
  return name==="Scale"
    ? zh ? "Scale：必须输入非零比例，例如 Scale Factor=2。未修改模型。"
      : "Scale: enter a nonzero factor, e.g. Scale Factor=2. No geometry changed."
    : zh ? "Rotate：必须输入角度，例如 Rotate Angle=90。Axis 仅支持世界 X、Y、Z 轴。未修改模型。"
      : "Rotate: enter an angle, e.g. Rotate Angle=90. Axis must be a world X, Y or Z axis. No geometry changed.";
}
