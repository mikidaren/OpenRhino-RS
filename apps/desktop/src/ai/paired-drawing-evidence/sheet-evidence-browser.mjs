"use strict";
// Anonymous evidence-only lab. No app import, writes, or document/geometry mutation.
const assert=Object.assign((ok,message)=>{if(!ok)throw Error(message??"invalid DXF framing");},
  {equal:(a,b,message)=>{if(a!==b)throw Error(message??"invalid DXF framing");}});
const M={mm:.001,cm:.01,m:1,ft:.3048,in:.0254};
const CODE={1:"in",2:"ft",4:"mm",5:"cm",6:"m"};
const num=s=>s!==undefined&&/^[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[-+]?\d+)?$/i.test(s.trim())?Number(s):NaN;
const eq=(a,b)=>Math.abs(a-b)<=1e-7*Math.max(Math.abs(a),Math.abs(b),1e-9);
const norm=s=>s.normalize("NFKC").trim().toUpperCase().replace(/\s+/g," ");
const key=p=>p.map(v=>Object.is(v,-0)?0:v).join(",");
const g=(r,i)=>r.tags.get(i)?.length===1?r.tags.get(i)[0]:undefined;
const get=(r,i)=>g(r,i)?.trim();
const geo=(r,i)=>[num(get(r,i)),num(get(r,i+10)),(r.tags.has(i+20)?num(get(r,i+20)):0)];
const at=(r,i)=>{const k=geo(r,i);return k.every(Number.isFinite)?k:null;};
const space=r=>{
  if(r.spaceEvidence)return [r.spaceEvidence.space,r.spaceEvidence.layout];
  const a=get(r,67),b=get(r,410);
  if(r.tags.has(67)&&a===undefined||r.tags.has(410)&&b===undefined)return ["unknown",null];
  if(a==="1"&&(!b||norm(b)!=="MODEL"))return ["paper",b??null];
  if((a===undefined||a==="0")&&(!b||norm(b)==="MODEL"))return ["model","Model"];
  return ["unknown",null];
};
function raw(input){
  const lines=input.split(/\r\n|\r|\n/);if(lines.at(-1)==="")lines.pop();
  assert.equal(lines.length%2,0,"incomplete input");
  const rows=[],metadata=[];let scope=null,done=false,ordinal=0,active=null,header=[],sections=new Set();
  const flush=()=>{
    if(active?.kind==="SECTION"){
      const first=active.ordered[0],name=first?.[0]===2?first[1].toUpperCase():null;
      assert(!scope&&name&&!sections.has(name));sections.add(name);scope=name;
      if(name==="HEADER")header.push(...active.ordered.slice(1));
    }else if(active?.kind==="ENDSEC"){assert(scope);scope=null;}
    else if(active?.kind==="EOF"){assert(!scope&&!done);done=true;}
    else if(active){
      if(scope==="ENTITIES")rows.push({...active,ordinal:ordinal++,section:scope});
      if(scope==="TABLES"&&active.kind==="DIMSTYLE")rows.push({...active,ordinal:null,section:scope});
      if((scope==="TABLES"&&active.kind==="BLOCK_RECORD")||(scope==="OBJECTS"&&active.kind==="LAYOUT"))
        metadata.push({...active,ordinal:null,section:scope});
    }
  };
  for(let i=0;i<lines.length;i+=2){
    assert(/^\d+$/.test(lines[i].trim())&&!done);
    const tag=Number(lines[i]),value=lines[i+1];
    if(tag===0){
      assert(active?.kind!=="EOF");flush();assert(!done);
      active={kind:norm(value),tags:new Map(),ordered:[]};
    }else if(active){
      assert(active.kind!=="EOF");
      const list=active.tags.get(tag)??[];list.push(value);active.tags.set(tag,list);
      active.ordered.push([tag,value.trim()]);
    }
  }
  flush();assert(done&&!scope);
  const links=verifiedLayouts(metadata);
  for(const row of rows.filter(x=>x.section==="ENTITIES")){
    const [area,explicit]=space(row),owner=ownerHandle(row),layout=links.get(owner);
    if(layout&&(area!==layout.space||(explicit&&norm(explicit)!==norm(layout.layout)))){
      row.spaceEvidence={space:"unknown",layout:null,reason:"owner-space-conflict",ownerHandle:owner};
    }else row.spaceEvidence={space:area,layout:layout?.layout??explicit,
      reason:layout?"verified-layout-owner":area==="paper"?"explicit-paper-flag":"entity-space-flag",ownerHandle:owner??null};
  }
  return {rows,header,metadata};
}
const hex=value=>value&&/^[0-9a-f]{1,16}$/i.test(value)?value.toUpperCase():null;
function ownerHandle(row){
  let depth=0;const found=[];
  for(const [code,value] of row.ordered){
    if(code===100&&depth===0)break;
    if(code===102&&value.startsWith("{"))depth++;
    else if(code===102&&value==="}")depth--;
    else if(code===330&&depth===0)found.push(hex(value));
  }
  return found.length===1?found[0]:null;
}
function subclass(row,name){
  const out=[];
  let active=false;
  for(const [code,value] of row.ordered){
    if(code===100){if(active)break;active=value===name;}
    else if(active)out.push([code,value]);
  }
  return out;
}
const single=(list,code)=>{
  const found=list.filter(x=>x[0]===code);
  return found.length===1?found[0][1]:undefined;
};
function verifiedLayouts(metadata){
  const byId=new Map(),res=new Map();
  for(const row of metadata){
    const id=hex(get(row,5));if(id)byId.set(id,byId.has(id)?null:row);
  }
  for(const [id,row] of byId){
    if(row?.kind!=="BLOCK_RECORD")continue;
    const owner=byId.get(hex(get(row,340))),fields=owner?.kind==="LAYOUT"?subclass(owner,"AcDbLayout"):[];
    const name=single(fields,1),back=hex(single(fields,330)),record=get(row,2);
    if(!name||back!==id||!record)continue;
    if(/^\*Model_Space$/i.test(record)&&norm(name)==="MODEL")res.set(id,{layout:name,space:"model"});
    else if(/^\*Paper_Space\d*$/i.test(record)&&norm(name)!=="MODEL")res.set(id,{layout:name,space:"paper"});
  }
  return res;
}
function title(value){
  const tokens=norm(value).split("|").map(s=>s.trim());
  let body="",buildingKey,relationKey;
  for(const s of tokens){
    let m;
    if((m=s.match(/^BUILDING ([A-Z0-9]+)$/))&&!buildingKey)buildingKey=m[1];
    else if((m=s.match(/^CUT ([A-Z0-9]+-[A-Z0-9]+)$/))&&!relationKey)relationKey=m[1];
    else if(!body)body=s;
    else return null;
  }
  const explicit=body.match(/^VIEW (PLAN|SECTION|ELEVATION) PAIR_KEY ([A-Z0-9_-]+)$/);
  if(explicit)return {kind:explicit[1].toLowerCase(),buildingKey,relationKey:explicit[2]};
  let kind;
  if(/^(?:(?:GROUND|FIRST|SECOND|ROOF|LEVEL [0-9]+) )?(?:FLOOR |ROOF )?PLAN$|^(?:[0-9]+F )?(?:平面图|平面図)$/.test(body))kind="plan";
  else if(/^(?:(?:NORTH|SOUTH|EAST|WEST|FRONT|REAR) )?ELEVATION$|^(?:北|南|东|西)?(?:立面图|立面図)$/.test(body))kind="elevation";
  else{
    const m=body.match(/^(?:SECTION|剖面图|断面図)(?: ([A-Z0-9]+-[A-Z0-9]+))?$/);
    if(!m||(relationKey&&m[1]&&relationKey!==m[1]))return null;
    kind="section";relationKey??=m[1];
  }
  return {kind,buildingKey,relationKey};
}
function components(lines){
  const parent=lines.map((_,i)=>i),endpoints=new Map(),getRoot=i=>{
    while(parent[i]!==i){parent[i]=parent[parent[i]];i=parent[i];}return i;
  };
  for(let i=0;i<lines.length;i++){
    for(const vertex of [lines[i].a,lines[i].b]){
      const k=key(vertex),j=endpoints.get(k);
      if(j===undefined)endpoints.set(k,i);else parent[getRoot(i)]=getRoot(j);
    }
  }
  const groups=new Map();
  lines.forEach((wire,i)=>{const r=getRoot(i),group=groups.get(r)??[];group.push(wire);groups.set(r,group);});
  return [...groups.values()].filter(group=>group.length>=3).map(group=>{
    const points=group.flatMap(x=>[x.a,x.b]);
    const bounds=[Infinity,Infinity,-Infinity,-Infinity];
    for(const [x,y] of points){bounds[0]=Math.min(bounds[0],x);bounds[1]=Math.min(bounds[1],y);
      bounds[2]=Math.max(bounds[2],x);bounds[3]=Math.max(bounds[3],y);}
    return {bounds,rows:group.map(x=>x.row),titles:[],space:"model",layout:"Model"};
  }).filter(g=>g.bounds[0]<g.bounds[2]&&g.bounds[1]<g.bounds[3]);
}
function styleUnits(rows){
  const styles=new Map();
  for(const r of rows.filter(x=>x.kind==="DIMSTYLE")){
    const name=get(r,2);if(!name)continue;
    if(styles.has(name)){styles.set(name,null);continue;}
    const match=get(r,3)?.match(/^<>\s*(mm|cm|m|ft|in)$/i);
    const factor=num(get(r,144)),alt=num(get(r,170)),type=num(get(r,277)),flags=num(get(r,70)??"0");
    // Only a local primary decimal style with explicit suffix and multiplier.
    styles.set(name,match&&Number.isFinite(factor)&&factor>0&&alt===0&&type===2&&flags===0
      ?{factor,unit:match[1].toLowerCase()}:null);
  }
  return styles;
}
function dimensionTextMetres(raw){
  let value=raw.replace(/[′’]/g,"'").replace(/[″”]/g,'"').normalize("NFKC").trim();
  const single=value.match(/^([+]?(?:\d+(?:\.\d*)?|\.\d+))\s*(mm|cm|m|ft|in|['"]|毫米|米)$/i);
  if(single){
    const label=single[2].toLowerCase(),unit={"'":"ft",'"':"in",米:"m",毫米:"mm"}[label]??label;
    return Number(single[1])*M[unit];
  }
  const mix=value.match(/^\+?(\d+)\s*'\s*[-–]?\s*(\d+)(?:\s+(\d+)\/(\d+))?\s*"$/);
  if(!mix)return null;
  const whole=Number(mix[2]),numerator=Number(mix[3]??0),den=Number(mix[4]??1);
  if(den<=0||numerator>=den||whole>=12)return null;
  return Number(mix[1])*M.ft + (whole+numerator/den)*M.in;
}
function units(rows,header,modelViews){
  const declarations=header.flatMap((x,i)=>x[0]===9&&norm(x[1])==="$INSUNITS"?[header[i+1]]:[]);
  const code=declarations.length===1&&declarations[0]?.[0]===70?num(declarations[0][1]):undefined;
  const fail=reason=>({status:"review",source:"none",unit:"unknown",reason,evidenceOrdinals:[]});
  if(declarations.length&&(code===undefined||(!CODE[code]&&code!==0)))return fail("conflicting-or-unsupported-header");
  const known=CODE[code],styles=styleUnits(rows),witnesses=[];
  const viewEndpoints=modelViews.map(view=>new Set(view.rows.flatMap(r=>[at(r,10),at(r,11)]).filter(Boolean).map(key)));
  const explicitNotes=rows.filter(r=>r.kind==="TEXT"&&space(r)[0]==="model").flatMap(r=>{
    const m=get(r,1)?.match(/^MODEL COORDINATE UNITS:\s*(mm|cm|m|ft|in)$/i);
    return m?[{value:M[m[1].toLowerCase()],ordinal:r.ordinal}]:[];
  });
  for(const r of rows.filter(r=>r.kind==="DIMENSION"&&space(r)[0]==="model")){
    const dim=num(get(r,70)),declared=num(get(r,42)),a=at(r,13),b=at(r,14),style=styles.get(get(r,3));
    if(!Number.isInteger(dim)||(dim&7)!==1||!a||!b||!style||
       r.tags.has(1001)||r.tags.has(1000)||r.tags.has(102)||(r.tags.has(1)&&g(r,1)!=="<>"))continue;
    const distance=Math.hypot(...a.map((v,i)=>v-b[i]));
    if(!(distance>0)||!Number.isFinite(declared)||!eq(distance,declared)||
        viewEndpoints.filter(v=>v.has(key(a))&&v.has(key(b))).length!==1)continue;
    witnesses.push({a:key(a),b:key(b),value:M[style.unit]*style.factor,ordinal:r.ordinal});
  }
  const candidates=[...(known?[{value:M[known],ordinal:null}]:[]),...explicitNotes,...witnesses];
  const first=candidates[0], conflicting=first&&candidates.find(entry=>!eq(entry.value,first.value));
  if(conflicting){
    const evidenceOrdinals=[first.ordinal,conflicting.ordinal].filter(ordinal=>ordinal!==null);
    return {...fail("conflicting-model-scale-evidence"),evidenceOrdinals,conflictingHeader:first.ordinal===null};
  }
  if(known)return {status:"resolved",source:"header",unit:known,metresPerRaw:M[known],
    evidenceOrdinals:witnesses.map(x=>x.ordinal)};
  const independent=witnesses.some((a,i)=>witnesses.slice(i+1).some(b=>![a.a,a.b].includes(b.a)&&![a.a,a.b].includes(b.b)));
  const inferred=Object.keys(M).find(x=>eq(M[x],candidates[0]?.value));
  if(!independent||!inferred||!explicitNotes.length)return fail("no-independent-scale-witness");
  return {status:"resolved",source:"verified-dimstyle",unit:inferred,metresPerRaw:M[inferred],
    evidenceOrdinals:[...explicitNotes.map(x=>x.ordinal),...witnesses.map(x=>x.ordinal)]};
}
function dimensionComparison(row,units,displayed){
  const unknown={status:"unknown",reason:"no-exact-world-length-evidence"};
  if(space(row)[0]!=="model"||units.status!=="resolved"||displayed<0||
      row.tags.has(1001)||row.tags.has(1000))return unknown;
  const a=at(row,13),b=at(row,14),t=num(get(row,70));
  if(!a||!b||!Number.isInteger(t)||!eq(b[2],a[2])||
    num(get(row,210)??"0")!==0||num(get(row,220)??"0")!==0||num(get(row,230)??"1")!==1)return unknown;
  let rawLength;
  if((t&7)===1&&row.tags.get(100)?.includes("AcDbAlignedDimension"))rawLength=Math.hypot(...a.map((x,i)=>x-b[i]));
  else if((t&7)===0&&row.tags.get(100)?.includes("AcDbRotatedDimension")){
    const aligned=subclass(row,"AcDbAlignedDimension"),rotated=subclass(row,"AcDbRotatedDimension");
    const direction=num(single(aligned,50)??single(rotated,50))*Math.PI/180;
    rawLength=Math.abs((b[0]-a[0])*Math.cos(direction)+(b[1]-a[1])*Math.sin(direction));
  }
  if(!(rawLength>0)||!Number.isFinite(rawLength))return unknown;
  const group42=num(get(row,42));
  if(row.tags.has(42)&&(!Number.isFinite(group42)||!eq(rawLength,group42)))
    return {status:"unknown",reason:"group42-contradicts-projected-geometry"};
  const projectedMetres=rawLength*units.metresPerRaw;
  return {status:Math.abs(displayed-projectedMetres)<=Math.max(.002,projectedMetres*.0002)?"matches":"conflict",
    reason:"literal-display-vs-same-native-dimension",rawLength,projectedMetres,displayedMetres:displayed,
    group42:row.tags.has(42)?"corroborates":"absent",authority:"per-record-diagnostic-only"};
}
function analyze(text){
  const {rows,header}=raw(text),views=components(rows.filter(r=>r.kind==="LINE"&&space(r)[0]==="model")
    .map(row=>({row,a:at(row,10),b:at(row,11)})).filter(r=>r.a&&r.b));
  for(const row of rows.filter(r=>r.kind==="VIEWPORT"&&space(r)[0]==="paper"&&space(r)[1])){
    const p=at(row,10),w=num(get(row,40)),h=num(get(row,41)),modelHeight=num(get(row,45));
    if(!p||!(w>0)||!(h>0)||!(modelHeight>0)||!(num(get(row,69))>1)||!(num(get(row,68))>0)||row.tags.has(340))continue;
    views.push({space:"paper",layout:space(row)[1],rows:[row],titles:[],
      bounds:[p[0]-w/2,p[1]-h/2,p[0]+w/2,p[1]+h/2],paperPerModelUnit:h/modelHeight});
  }
  const ambiguous=[];
  for(const r of rows.filter(r=>r.kind==="TEXT"||r.kind==="MTEXT")){
    const z=get(r,1),t=z&&(r.kind==="TEXT"||!r.tags.has(3))?title(z):null,p=at(r,10),[s,l]=space(r);
    if(!t||!p||s!=="model")continue; // No caption-to-viewport ownership inference.
    const matches=views.filter(v=>{
      const [x0,y0,x1,y1]=v.bounds,w=x1-x0,h=y1-y0;
      return v.space===s&&v.layout===l&&p[0]>=x0+0.1*w&&p[0]<=x1-0.1*w&&
        p[1]>=y0-.2*h&&p[1]<=y0+.33*h;
    });
    if(matches.length===1)matches[0].titles.push({t,ordinal:r.ordinal});
    else if(matches.length>1)ambiguous.push(r.ordinal);
  }
  const descriptors=views.map(v=>{
    const unique=new Map(v.titles.map(x=>[JSON.stringify(x.t),x.t]));
    const picked=unique.size===1?[...unique.values()][0]:null;
    return {id:v.space+":"+v.rows[0].ordinal,kind:picked?.kind??"unknown",space:v.space,layout:v.layout,
      status:picked?"confirmed":"review",buildingKey:picked?.buildingKey,relationKey:picked?.relationKey,
      titleAuthority:picked?"unique-local-title":"none",relationshipAuthority:false,
      bounds:Object.freeze([...v.bounds]),rawOrdinals:v.rows.map(x=>x.ordinal),sourceHandles:v.rows.map(x=>({rawOrdinal:x.ordinal,handle:get(x,5)??null})),titleOrdinals:v.titles.map(x=>x.ordinal),
      ...(v.paperPerModelUnit!==undefined?{paperPerModelUnit:v.paperPerModelUnit}:{}),
      ...(picked?{}:{reason:unique.size>1?"conflicting-anchored-titles":"no-unique-anchored-title"})};
  });
  const resolved=units(rows,header,views.filter(v=>v.space==="model"));
  const displayedDimensionOverrides=rows.filter(r=>r.kind==="DIMENSION"&&get(r,1)).flatMap(r=>{
    const metres=dimensionTextMetres(get(r,1));
    return metres===null?[]:[{rawOrdinal:r.ordinal,sourceHandle:get(r,5)??null,space:space(r)[0],
      styleName:get(r,3)??null,physicalMetres:metres,authority:"display-only",comparison:dimensionComparison(r,resolved,metres)}];
  });
  return {views:descriptors,units:resolved,ambiguousTitleOrdinals:ambiguous,displayedDimensionOverrides,
    // Evidence is not a prompt side effect. Review is opt-in for a downstream
    // geometry consumer that specifically requires the unresolved scope.
    requiredReviewCount:descriptors.filter(v=>v.space==="model"&&v.status==="review").length+(resolved.status==="review"?1:0)};
}
export {raw,space,get,at,dimensionTextMetres};
function analyzeSource(text){
  try{return analyze(text);}catch{
    return {views:[],units:{status:"review",source:"none",unit:"unknown",reason:"invalid-dxf-framing",evidenceOrdinals:[]},
      ambiguousTitleOrdinals:[],displayedDimensionOverrides:[],requiredReviewCount:1};
  }
}
export {analyzeSource as analyze};
