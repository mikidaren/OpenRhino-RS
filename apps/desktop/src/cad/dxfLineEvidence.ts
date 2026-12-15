// Raw eligibility evidence: lossy CadEntity fields do not certify ordinary DXF.
type Tags = Map<number, string[]>;
type Point = [number, number, number];
type DefEvidence = { name:string; base:Point; members:number; ok:boolean };
type RootEvidence = { name:string; placement:string; ok:boolean };

function number(tags:Tags, code:number, fallback=0) {
  const a=tags.get(code);
  return !a ? fallback : a.length===1 && a[0] ? Number(a[0]) : NaN;
}
function zero(tags:Tags, ...codes:number[]) {
  return codes.every(code=>(tags.get(code) ?? []).every(value=>value!=="" && Number(value)===0));
}
function point(tags:Tags, code=10):Point {
  return [number(tags,code),number(tags,code+10),number(tags,code+20)];
}
const text = (tags:Tags,code:number,fallback="") => tags.get(code)?.[0] || fallback;

export function insertEvidenceKey(name:string,layer:string,at:Point,scale:Point,angle:number) {
  return JSON.stringify([name.toUpperCase(),layer.toUpperCase(),at,scale,angle]);
}

function supportedStyle(tags:Tags) {
  return number(tags,62,256)===256 && number(tags,370,-1)===-1 &&
    ![347,390,420,430,440].some(code=>tags.has(code)) &&
    /^(?:BYLAYER|CONTINUOUS)$/i.test(text(tags,6,"BYLAYER")) &&
    (tags.get(6)?.length ?? 0)<=1 && number(tags,48,1)===1;
}

function insert(tags:Tags) {
  const name=text(tags,2), at=point(tags), scale:Point=[number(tags,41,1),number(tags,42,1),number(tags,43,1)];
  const angle=number(tags,50);
  return {
    name, placement:insertEvidenceKey(name,text(tags,8,"0"),at,scale,angle),
    ok:!!name && tags.get(2)?.length===1 && supportedStyle(tags) && at.every(Number.isFinite) &&
      scale.every(n=>Number.isFinite(n) && n!==0) && Number.isFinite(angle) &&
      zero(tags,39,44,45,60,66,67,210,220) && number(tags,230,1)===1 &&
      number(tags,70,1)===1 && number(tags,71,1)===1,
  };
}

function declaredDecimal(tags:Tags,code:number) {
  const values=tags.get(code);
  if (values?.length!==1 || !/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(values[0])) return NaN;
  return Number(values[0]);
}

function circularNeighbor(kind:string,tags:Tags) {
  const radius=declaredDecimal(tags,40);
  const center=[declaredDecimal(tags,10),declaredDecimal(tags,20),tags.has(30)?declaredDecimal(tags,30):0];
  if (!Number.isFinite(radius) || !(radius>0) || !center.every(Number.isFinite)) return false;
  if (kind==="CIRCLE") return !tags.has(50) && !tags.has(51);
  const a=declaredDecimal(tags,50), b=declaredDecimal(tags,51);
  if (!(a>=0 && a<=360 && b>=0 && b<=360)) return false;
  const difference=b-a, sweep=difference>0 ? difference : difference+360;
  // Match the ordinary converter's near-full-circle cutoff. Equal ends
  // describe no unambiguous ARC, rather than an implicitly full circle.
  return sweep>0 && sweep<360-180e-6/Math.PI;
}

function ordinary(kind:string,tags:Tags,editableRoot=false) {
  if (kind==="INSERT") return insert(tags).ok;
  if (!zero(tags,39,60,67,210,220) || number(tags,230,1)!==1 || !supportedStyle(tags)) return false;
  if (kind==="ARC" || kind==="CIRCLE") return editableRoot && circularNeighbor(kind,tags);
  if (kind==="LINE") {
    return [10,20,11,21].every(code=>tags.has(code)) && point(tags).every(Number.isFinite) &&
      point(tags,11).every(Number.isFinite);
  }
  if (kind!=="LWPOLYLINE" || tags.has(30) || !zero(tags,40,41,42,43) || ![0,1].includes(number(tags,70))) return false;
  const xs=tags.get(10) ?? [], ys=tags.get(20) ?? [];
  const order=tags.get(-20) ?? [];
  return xs.length>=2 && xs.length===ys.length && number(tags,90,xs.length)===xs.length &&
    order.every((code,i)=>code===(i%2 ? "20" : "10")) &&
    [...xs,...ys].every(s=>s && Number.isFinite(Number(s))) && Number.isFinite(number(tags,38));
}

export function inspectDxfLineEvidence(source:string) {
  const definitions=new Map<string,DefEvidence>(), roots:RootEvidence[]=[];
  const nonLineRecords=new Map<string,number>(), uncertifiedRootKinds=new Map<string,number>();
  const seenSections=new Set<string>();
  let modelRecords=0;
  let section="", block:DefEvidence|undefined, paper=0, sawEof=false, cursor=0, kind="";
  let tags:Tags = new Map();
  function process() {
    if (kind==="SECTION") {
      if (section || sawEof || tags.get(2)?.length!==1) throw Error("Invalid DXF section");
      section=text(tags,2).toUpperCase();
      if (!section || seenSections.has(section)) throw Error("Unrecognized or repeated DXF section");
      seenSections.add(section);
      return;
    }
    if (kind==="ENDSEC") {
      if (block) throw Error("Unclosed DXF block");
      section=""; return;
    }
    if (kind==="EOF") { if (sawEof || section) throw Error("Invalid DXF EOF"); sawEof=true; return; }
    if (kind && sawEof) throw Error("Unexpected record after DXF EOF");
    if (section==="BLOCKS") {
      if (kind==="BLOCK") {
        if (block) throw Error("Unclosed DXF block");
        const name=text(tags,2), base=point(tags);
        const key=name.toUpperCase(), prior=definitions.get(key);
        if (prior) prior.ok=false;
        block={name,base,members:0,ok:!!name && !prior && base.every(Number.isFinite) &&
          number(tags,70)===0 && !text(tags,1)};
        definitions.set(key,block);
        return;
      }
      if (kind==="ENDBLK") { block=undefined; return; }
      if (!block || !kind) return;
      block.members++;
      if (!ordinary(kind,tags) || number(tags,67)!==0) block.ok=false;
    } else if (section==="ENTITIES") {
      if (number(tags,67)===1) { paper++; return; }
      modelRecords++;
      if (!ordinary(kind,tags,true)) uncertifiedRootKinds.set(kind,(uncertifiedRootKinds.get(kind) ?? 0)+1);
      if (kind==="INSERT") roots.push(insert(tags));
    }
    if ((section==="ENTITIES" || section==="BLOCKS") && kind && !ordinary(kind,tags,section==="ENTITIES")) {
      nonLineRecords.set(kind,(nonLineRecords.get(kind) ?? 0)+1);
    }
  }
  const readLine=()=>{
    const start=cursor;
    while (cursor<source.length && source[cursor]!=="\n" && source[cursor]!=="\r") cursor++;
    const result=source.slice(start,cursor).trim();
    if (source[cursor]==="\r" && source[cursor+1]==="\n") cursor++;
    cursor++;
    return result;
  };
  while (cursor<source.length) {
    const codeText=readLine();
    if (cursor>=source.length && !codeText) break;
    if (cursor>=source.length || !/^\d+$/.test(codeText)) throw Error("Incomplete DXF group");
    const code=Number(codeText), value=readLine();
    if (code===0) {
      process(); kind=value.toUpperCase(); tags=new Map();
    } else if (kind==="SECTION" || section==="ENTITIES" || section==="BLOCKS") {
      const row=tags.get(code) ?? [];
      row.push(value); tags.set(code,row);
      if (kind==="LWPOLYLINE" && (code===10 || code===20)) {
        const order=tags.get(-20) ?? [];
        order.push(String(code)); tags.set(-20,order);
      }
    }
  }
  process();
  if (!sawEof || section || block) throw Error("Incomplete DXF source");
  return {definitions,roots,paper,modelRecords,nonLineRecords:Object.fromEntries(nonLineRecords),
    uncertifiedRootKinds:Object.fromEntries(uncertifiedRootKinds)};
}
