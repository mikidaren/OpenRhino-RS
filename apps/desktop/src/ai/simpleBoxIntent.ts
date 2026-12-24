type BoxDimensions = Readonly<{width:number;depth:number;height:number}>;
type BoxRequest = {kind:"ready";dimensions:BoxDimensions}|{kind:"needs-dimensions";reason?:"non-positive"};
type Quantity = {value:number;unit?:string};

const english=/^(?:please\s+)?(?:(?:create|draw|make|model|build)\s+)?(?:(?:a|one|single)\s+)?(?:(?:single|simple)\s+)*(?:box|rectangular prism|cuboid)\b/i;
const chinese=/^(?:请\s*)?(?:(?:创建|画|绘制|建模|建|做)\s*)?(?:一个|单个|一只)?\s*(?:简单的?)?\s*(?:长方体|盒子|方盒)/;
const labels=/^(width\b|depth\b|height\b|宽度?|进深|深度?|高度?)\s*(?:(?:is\b|为|是)\s*)?[:：=]?\s*/i;
const units=/^(millimet(?:ers?|res?)|centimet(?:ers?|res?)|met(?:ers?|res?)|mm|cm|m|ft|feet|foot|yd|yard[s]?|in|inch(?:es)?)(?![a-z])|^(毫米|厘米|英尺|米|英寸|码)/i;
const number=/^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?/i;
const delimiters=/^(?:[\s,:，、：;；—–]+|and\b\s*|和\s*)+/i;
const trimEnd=(text:string)=>text.trim().replace(/[。.!！?？]+$/, "").trim();
const strip=(text:string)=>text.replace(delimiters,"");
const need:BoxRequest={kind:"needs-dimensions"};

export const simpleBoxDimensionHint=(zh:boolean)=>zh
  ? "本地引擎：单个长方体需明确宽、进深和高，并注明单位。例：宽 4 米，进深 3 米，高 2 米。未生成命令。"
  : "Local engine: a single box needs width, depth and height with units (e.g. width 4 m, depth 3 m, height 2 m). No command generated.";

function quantity(text:string):[Quantity,string]|null {
  const found=number.exec(text);
  if(!found)return null;
  let remaining=text.slice(found[0].length).trimStart();
  const unit=units.exec(remaining);
  if(unit) remaining=remaining.slice(unit[0].length);
  return [{value:Number(found[0]),unit:unit?.[0].toLowerCase()},remaining];
}

function metres({value,unit}:Quantity) {
  if(!unit||!Number.isFinite(value))return;
  if(unit==="m"||unit==="米"||/^met/.test(unit))return value;
  if(unit==="mm"||unit==="毫米"||/^millimet/.test(unit))return value/1000;
  if(unit==="cm"||unit==="厘米"||/^centimet/.test(unit))return value/100;
  if(["ft","feet","foot","英尺"].includes(unit))return value*0.3048;
}

function ready(w?:Quantity,d?:Quantity,h?:Quantity):BoxRequest {
  if(!w||!d||!h)return need;
  const width=metres(w),depth=metres(d),height=metres(h);
  if(width===undefined||depth===undefined||height===undefined||
     ![width,depth,height].every(Number.isFinite))return need;
  if([w,d,h].some(q=>q.value<=0))return {kind:"needs-dimensions",reason:"non-positive"};
  if(![width,depth,height].every(v=>v>0))return need; // conversion underflow
  return {kind:"ready",dimensions:{width,depth,height}};
}

function axis(label:string):keyof BoxDimensions {
  if(/^(width|宽)/i.test(label))return "width";
  if(/^(depth|进深|深)/i.test(label))return "depth";
  return "height";
}

/** A deliberately small, anchored grammar. Compound architectural requests
 * remain with their existing workflow, not a partial single-Box plan. */
export function simpleBoxIntent(prompt:string):BoxRequest|null {
  const text=trimEnd(prompt);
  const name=english.exec(text)??chinese.exec(text);
  if(!name)return null;
  const tail=strip(text.slice(name[0].length))
    .replace(/^(?:with dimensions\b|with\b|尺寸(?:为|是)?|的)/i,"").replace(delimiters,"");
  if(!tail)return need;
  if(labels.test(tail)) {
    const dims:Partial<Record<keyof BoxDimensions,Quantity>>={};
    let input=tail,duplicate=false;
    while(input) {
      const found=labels.exec(input);
      if(!found)return null; // extra clause, not this primitive grammar
      const key=axis(found[1]!);
      const next=quantity(input.slice(found[0].length));
      if(!next)return need;
      duplicate ||= Object.prototype.hasOwnProperty.call(dims,key);
      const [q,remaining]=next;
      dims[key]=q;
      input=strip(remaining);
    }
    return duplicate ? need : ready(dims.width,dims.depth,dims.height);
  }
  // A multiplication triplet may use three explicit units, or a single
  // shared suffix; mixed omission never receives an implicit conversion.
  const first=quantity(tail);
  if(!first)return null;
  const separator=/^\s*[×xX*]\s*/;
  const gap1=separator.exec(first[1]);
  if(!gap1)return first[1].trim()?null:need;
  const second=quantity(first[1].slice(gap1[0].length));
  if(!second)return need;
  const gap2=separator.exec(second[1]);
  if(!gap2)return second[1].trim()?null:need;
  const third=quantity(second[1].slice(gap2[0].length));
  if(!third)return need;
  if(third[1].trim())return null;
  const common=!first[0].unit&&!second[0].unit?third[0].unit:undefined;
  return ready({...first[0],unit:first[0].unit??common},
    {...second[0],unit:second[0].unit??common},third[0]);
}
