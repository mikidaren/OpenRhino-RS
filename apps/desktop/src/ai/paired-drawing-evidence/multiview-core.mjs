// Portable evidence core. No Node APIs, file transfers, UI or model writes.
const ref=r=>({handle:r.handle,ordinal:r.ordinal+1}); // external raw ordinal contract is 1-based
const n=(a,b)=>Math.abs(a-b)<=1e-7*Math.max(1,Math.abs(a),Math.abs(b));
const clip=(v,lo,hi)=>v>=lo-1e-8*Math.max(1,Math.abs(lo))&&v<=hi+1e-8*Math.max(1,Math.abs(hi));
const normalized=s=>(s??"").normalize("NFKC").trim().replace(/\s+/g," ");
const key=p=>p.join(",");
function metricLabel(s){
  let text=normalized(s).replace(/[′’]/g,"'").replace(/[″”]/g,'"');
  const sign=text.startsWith("-")?-1:1;
  text=text.replace(/^(?:[-+±])\s*/,"");
  const decimal=/^(\d+(?:\.\d*)?|\.\d+)\s*(mm|cm|m|ft|in|毫米|厘米|米)$/i.exec(text);
  if(decimal){
    const unit=decimal[2].toLowerCase(),factor={mm:.001,cm:.01,m:1,ft:.3048,in:.0254,毫米:.001,厘米:.01,米:1}[unit];
    return Number(decimal[1])*factor*sign;
  }
  const imperial=/^(\d+)'\s*[-–]?\s*(\d+)(?:\s+(\d+)\/(\d+))?"$/.exec(text);
  if(!imperial)return null;
  const inches=Number(imperial[2]),top=Number(imperial[3]??0),bottom=Number(imperial[4]??1);
  if(inches>=12||bottom<=0||top>=bottom)return null;
  return sign*(Number(imperial[1])*.3048+(inches+top/bottom)*.0254);
}
function box(group,by){
  const lines=group.rawOrdinals.map(i=>by.get(i));
  if(lines.length!==4||lines.some(l=>!l||l.kind!=="LINE"||l.space!=="model"||!l.p10||!l.p11))return null;
  const points=new Map(),edges=new Set(),z=lines[0].p10[2];
  for(const l of lines){
    const a=l.p10,b=l.p11;
    if(a[2]!==z||b[2]!==z||(a[0]===b[0])===(a[1]===b[1]))return null;
    const ka=key(a),kb=key(b),id=ka<kb?ka+"|"+kb:kb+"|"+ka;
    if(edges.has(id))return null; edges.add(id);
    for(const p of [a,b]){
      const k=key(p);points.set(k,{p,count:(points.get(k)?.count??0)+1});
    }
  }
  if(points.size!==4||[...points.values()].some(p=>p.count!==2))return null;
  const x=[...points.values()].map(v=>v.p[0]),y=[...points.values()].map(v=>v.p[1]);
  return {bbox:[Math.min(...x),Math.min(...y),Math.max(...x),Math.max(...y)],lines,z};
}
const references=rows=>[...new Map(rows.map(r=>[r.ordinal,ref(r)])).values()];
function examine(text,engine,{includeUnitProvenance=false}={}){
  const effects={documentWrites:0,historyWrites:0,editableObjects:0,commands:[]};
  const base={schema:"tomo-cad-wish-multiview-v1",units:{status:"review",source:"none",unit:null,metresPerRawUnit:null},
    views:[],levels:[],ignoredPaper:[],effects};
  const found=engine.analyze(text);
  let inventory;
  try{inventory=engine.raw(text);}catch{return base;}
  if(!inventory?.rows||!found?.views)return base;
  const rows=inventory.rows.filter(r=>Number.isSafeInteger(r.ordinal)).map(r=>{
    const [space,layout]=engine.space(r);
    return {ordinal:r.ordinal,kind:r.kind,space,layout,handle:engine.get(r,5),
      layer:engine.get(r,8),text:engine.get(r,1),height:Number(engine.get(r,40)),
      viewportId:Number(engine.get(r,69)),p10:engine.at(r,10),p11:engine.at(r,11),p12:engine.at(r,12),
      p13:engine.at(r,13),p14:engine.at(r,14)};
  });
  const by=new Map(rows.map(r=>[r.ordinal,r]));
  if(by.size!==rows.length||new Set(rows.map(r=>r.handle)).size!==rows.length||rows.some(r=>typeof r.handle!=="string"||!/^[0-9A-F]{1,16}$/i.test(r.handle)))return base;
  base.ignoredPaper=references(rows.filter(r=>r.space==="paper"&&(r.kind!=="VIEWPORT"||r.viewportId>1)));
  const evidence=found.units,k=evidence.status==="resolved"&&evidence.metresPerRaw>0&&Number.isFinite(evidence.metresPerRaw)?
    evidence.metresPerRaw:null;
  if(k)base.units={status:"confirmed",source:evidence.source,unit:evidence.unit,metresPerRawUnit:k};
  if(includeUnitProvenance){
    const observed=Array.isArray(evidence.evidenceOrdinals)?evidence.evidenceOrdinals.flatMap(i=>{
      const row=by.get(i);return row?.space==="model"?[row]:[];
    }):[];
    base.unitProvenance=k&&evidence.source==="header"?{kind:"dxf-header",tag:"$INSUNITS"}:
      k&&evidence.source==="verified-dimstyle"&&observed.length?{kind:"verified-dimstyle",records:references(observed)}:null;
  }
  const views=[];
  for(const group of found.views){
    if(group.status!=="confirmed"||group.space!=="model"||!group.buildingKey||group.titleOrdinals.length!==1)continue;
    const title=by.get(group.titleOrdinals[0]),outline=box(group,by);
    if(!title||title.kind!=="TEXT"||title.space!=="model"||!outline)continue;
    const [x0,y0,x1,y1]=outline.bbox;
    const region=rows.filter(r=>r.space==="model"&&r.kind==="TEXT"&&r.p10&&r.p10[2]===outline.z&&r.layer!==title.layer&&
      clip(r.p10[0],x0,x1)&&clip(r.p10[1],y0,y1)&&/^L[0-9]{2,4}$/.test(normalized(r.text).toUpperCase()));
    const direction=/(?:^|\|\s*)(NORTH|SOUTH|EAST|WEST|FRONT|REAR) ELEVATION(?:\s*\||$)/i.exec(normalized(title.text));
    const floor=group.kind==="plan"&&region.length===1?normalized(region[0].text).toUpperCase():null;
    const id=group.kind==="plan"&&floor?group.buildingKey+":"+floor+":plan":
      group.kind==="elevation"&&direction?group.buildingKey+":"+direction[1].toLowerCase()+":elevation":
      group.kind==="section"&&group.relationKey?group.buildingKey+":"+group.relationKey+":section":null;
    if(!id)continue;
    views.push({id,group,outline,title,floor,building:group.buildingKey});
  }
  if(new Set(views.map(v=>v.id)).size!==views.length)return base;
  for(const v of views){
    const [x0,y0,x1,y1]=v.outline.bbox;
    base.views.push({id:v.id,kind:v.group.kind,space:"model",title:ref(v.title),outline:references(v.outline.lines),
      extentsM:k?[(x1-x0)*k,(y1-y0)*k]:null});
  }
  const vertical=views.filter(v=>v.group.kind==="elevation"||v.group.kind==="section");
  // Associate an annotation geometrically, not merely via repeated L01 text.
  // A horizontal guide must span the whole view plus at least one outer side;
  // the original text insertion must be within the guide and one glyph above.
  const measure=v=>{
    const [x0,y0,x1,y1]=v.outline.bbox,z=v.outline.z;
    const ids=new Set(v.outline.lines.map(r=>r.ordinal));
    const guides=rows.filter(r=>r.kind==="LINE"&&r.space==="model"&&!ids.has(r.ordinal)&&r.p10&&r.p11&&
      r.p10[2]===z&&r.p11[2]===z&&n(r.p10[1],r.p11[1])&&clip(r.p10[1],y0,y1)&&
      (Math.min(r.p10[0],r.p11[0])<x0||Math.max(r.p10[0],r.p11[0])>x1)&&
      clip(x0,Math.min(r.p10[0],r.p11[0]),Math.max(r.p10[0],r.p11[0]))&&
      clip(x1,Math.min(r.p10[0],r.p11[0]),Math.max(r.p10[0],r.p11[0])));
    const notes=rows.filter(r=>r.kind==="TEXT"&&r.space==="model"&&r.p10?.[2]===z&&r.height>0);
    const values=new Map();
    for(const note of notes){
      const label=/^(L[0-9]{2,4}) (?:DATUM|標高|标高|LEVEL) (.+)$/i.exec(normalized(note.text));
      if(!label)continue;
      const hits=guides.filter(g=>clip(note.p10[0],Math.min(g.p10[0],g.p11[0]),Math.max(g.p10[0],g.p11[0]))&&
        clip(note.p10[1]-g.p10[1],0,note.height));
      if(hits.length===1){
        const floor=label[1].toUpperCase(),existing=values.get(floor)??[];
        values.set(floor,[...existing,{guide:hits[0],note,value:metricLabel(label[2])}]);
      }else if(hits.length>1){
        const floor=label[1].toUpperCase(),existing=values.get(floor)??[];
        values.set(floor,[...existing,...hits.map(guide=>({guide,note,value:null}))]);
      }
    }
    const dimensions=rows.filter(r=>r.kind==="DIMENSION"&&r.space==="model"&&r.p13&&r.p14&&
      r.p13[2]===z&&r.p14[2]===z&&n(r.p13[0],r.p14[0])&&!n(r.p13[1],r.p14[1])&&
      clip(r.p13[0],x0,x1)&&clip(r.p14[0],x0,x1)&&clip(r.p13[1],y0,y1)&&clip(r.p14[1],y0,y1));
    return {v,values,guides,dimensions};
  };
  const measurements=vertical.map(measure);
  for(const building of new Set(views.filter(v=>v.floor).map(v=>v.building))){
    const floors=[...new Set(views.filter(v=>v.building===building&&v.floor).map(v=>v.floor))].sort((a,b)=>+a.slice(1)-+b.slice(1));
    const baseFloor=floors[0],scopes=measurements.filter(m=>m.v.building===building), confirmed=new Map();
    for(const floor of floors){
      const observed=scopes.flatMap(s=>(s.values.get(floor)??[]).flatMap(r=>[r.guide,r.note]));
      const matches=scopes.map(s=>({s,all:s.values.get(floor)??[]}));
      const fail=(reason,additional=[])=>base.levels.push({id:building+":"+floor,status:"review",reason,elevationM:null,
        aboveBaseM:null,witnesses:references([...observed,...additional])});
      if(!k){fail("unresolved-model-units");continue;}
      if(scopes.length<2){fail("missing-counterpart-view");continue;}
      if(matches.some(m=>m.all.length!==1||m.all[0].value===null)){
        // An unlabelled guide linked by a dimension is useful to show
        // what is missing, never as a substitute physical level value.
        const available=[];
        if(floor!==baseFloor){
          for(const {s,all} of matches){
            const start=s.values.get(baseFloor);
            if(all.length||start?.length!==1)continue;
            const y=start[0].guide.p10[1];
            const hits=s.dimensions.flatMap(r=>{
              const [a,b]=[r.p13[1],r.p14[1]];
              const top=n(a,y)?b:n(b,y)?a:null;
              return top===null?[]:s.guides.filter(g=>n(g.p10[1],top));
            });
            const one=[...new Set(hits)];
            if(one.length===1)available.push(one[0]);
          }
        }
        fail("missing-datum",available);continue;
      }
      const values=matches.map(m=>m.all[0].value);
      if(values.some(v=>!n(v,values[0]))){fail("cross-view-datum-conflict");continue;}
      const bad=[];
      if(floor!==baseFloor){
        if(!confirmed.has(baseFloor)){fail("missing-datum");continue;}
        let badAlignment=false;
        for(const {s,all} of matches){
          const bot=s.values.get(baseFloor), top=all[0], lowY=bot[0].guide.p10[1], highY=top.guide.p10[1];
          const delta=(highY-lowY)*k;
          if(!(delta>0)||!n(delta,top.value-bot[0].value))badAlignment=true;
          for(const dim of s.dimensions){
            const lo=Math.min(dim.p13[1],dim.p14[1]),hi=Math.max(dim.p13[1],dim.p14[1]),shown=metricLabel(dim.text);
            if(n(lo,lowY)&&n(hi,highY)&&shown!==null&&!n(shown,delta))bad.push(dim);
          }
        }
        if(badAlignment){fail("cross-view-datum-conflict");continue;}
      }
      if(bad.length){fail("dimension-override-conflict",bad);continue;}
      const value=values[0];
      confirmed.set(floor,value);
      base.levels.push({id:building+":"+floor,status:"confirmed",reason:null,elevationM:value,
        aboveBaseM:value-confirmed.get(baseFloor),witnesses:references(observed)});
    }
  }
  const section=sectionReport({found,rows,by,views,levels:base.levels,k,measure});
  if(section)base.section=section;
  return base;
}
function qualifiedSectionTitle(row){
  if(row?.kind!=="TEXT"||row.space!=="model")return null;
  const parts=normalized(row.text).toUpperCase().split("|").map(x=>x.trim());
  const building=parts.flatMap(x=>/^BUILDING ([A-Z0-9]+)$/.exec(x)?.slice(1)??[]);
  const cut=parts.flatMap(x=>/^(?:SECTION|剖面图|断面図) ([A-Z0-9]+-[A-Z0-9]+)$/.exec(x)?.slice(1)??[]);
  return parts.length===2&&building.length===1&&cut.length===1?{building:building[0],cut:cut[0],row}:null;
}
function cutMarks(plan,cut,rows){
  const [x0,y0,x1,y1]=plan.outline.bbox,z=plan.outline.z, names=cut.split("-");
  const centers=rows.filter(r=>r.kind==="LINE"&&r.space==="model"&&/(?:^|-)SECTION-CUT$/i.test(r.layer??"")&&
    r.p10&&r.p11&&r.p10[2]===z&&r.p11[2]===z&&n(r.p10[1],r.p11[1])&&r.p10[1]>y0&&r.p10[1]<y1&&
    Math.min(r.p10[0],r.p11[0])<x0&&Math.max(r.p10[0],r.p11[0])>x1);
  const candidates=[];
  for(const center of centers){
    const left=Math.min(center.p10[0],center.p11[0]),right=Math.max(center.p10[0],center.p11[0]),y=center.p10[1];
    const arrows=rows.filter(r=>{
      if(r.kind!=="SOLID"||r.space!=="model"||r.layer!==center.layer)return false;
      const pts=[r.p10,r.p11,r.p12,r.p13];
      if(pts.some(p=>!p||p[2]!==z)||new Set(pts.map(key)).size!==3)return false;
      // Triangle: two true base vertices on the cut line, a distinct apex.
      const baseline=[...new Set(pts.filter(p=>n(p[1],y)).map(p=>p[0]))];
      if(baseline.length!==2)return false;
      const lo=Math.min(...pts.map(p=>p[0])),hi=Math.max(...pts.map(p=>p[0]));
      return (lo>=left&&hi<x0)||(lo>x1&&hi<=right);
    });
    const sides=[arrows.filter(r=>r.p10[0]<x0),arrows.filter(r=>r.p10[0]>x1)];
    if(sides.some(list=>list.length!==1))continue;
    const arrowsAcross=sides.map(list=>list[0]),endNames=[];
    const senses=arrowsAcross.map(r=>[r.p10,r.p11,r.p12,r.p13].find(p=>!n(p[1],y))[1]>y);
    if(senses[0]!==senses[1])continue;
    for(let i=0;i<2;i++){
      const a=arrowsAcross[i],xs=[a.p10,a.p11,a.p12,a.p13].map(p=>p[0]),lo=Math.min(...xs),hi=Math.max(...xs);
      const labels=rows.filter(r=>r.kind==="TEXT"&&r.space==="model"&&r.layer===center.layer&&r.p10?.[2]===z&&
        r.height>0&&normalized(r.text).toUpperCase()===names[i]&&((i===0&&r.p10[0]<x0)||(i===1&&r.p10[0]>x1))&&
        clip(r.p10[0],lo-r.height,hi+r.height)&&clip(r.p10[1],y-r.height,y+r.height));
      if(labels.length===1)endNames.push(labels[0]);
    }
    if(endNames.length===2)candidates.push({id:plan.id,centerline:ref(center),arrowheads:references(arrowsAcross),endNames:references(endNames)});
  }
  return candidates.length===1?candidates[0]:null;
}
function sectionReport({found,rows,by,views,levels,k,measure}){
  const options=found.views.flatMap(group=>{
    if(group.space!=="model"||!group.titleOrdinals.length)return [];
    const titles=group.titleOrdinals.map(i=>qualifiedSectionTitle(by.get(i))), outline=box(group,by);
    if(!outline||titles.some(t=>!t)||new Set(titles.map(t=>t.cut)).size!==1)return [];
    return [{group,titles,outline}];
  });
  if(!options.length)return null;
  // This envelope reports one targeted section only. No choosing by order,
  // area, proximity or "majority" title if the sheet presents alternatives.
  if(options.length!==1)return null;
  const {group,titles,outline}=options[0],cut=titles[0].cut, id="section:"+cut;
  const buildings=[...new Set(titles.map(t=>t.building))].sort(),[x0,y0,x1,y1]=outline.bbox;
  const outlineIDs=new Set(outline.lines.map(r=>r.ordinal));
  const interior=rows.filter(r=>r.kind==="LINE"&&r.space==="model"&&!outlineIDs.has(r.ordinal)&&
    [r.p10,r.p11].every(p=>p&&p[2]===outline.z&&p[0]>x0&&p[0]<x1&&p[1]>y0&&p[1]<y1));
  const plans=views.filter(v=>v.floor&&buildings.includes(v.building));
  const cuts=plans.map(v=>cutMarks(v,cut,rows)).filter(Boolean);
  const view={id,kind:"section",space:"model",building:null,status:"review",titles:titles.map(t=>({building:t.building,source:ref(t.row)})),
    cuts,outline:references(outline.lines),interior:references(interior),extentsM:k?[(x1-x0)*k,(y1-y0)*k]:null,
    levels:[],question:null};
  if(buildings.length!==1)return {...view,question:{code:"conflicting-qualified-section-title",scope:id,buildings,
    evidence:references(titles.map(t=>t.row))}};
  const building=buildings[0];
  if(group.status!=="confirmed"||group.buildingKey!==building||group.relationKey!==cut||
    !k||!plans.length||cuts.length!==plans.length||plans.some(p=>!n(p.outline.bbox[2]-p.outline.bbox[0],x1-x0)))
    return {...view,question:{code:"unverified-section-cut-link",scope:id,buildings,evidence:references(titles.map(t=>t.row))}};
  const actual=measure({group,outline,building}), known=levels.filter(l=>l.id.startsWith(building+":"));
  if(!known.length||known.some(l=>l.status!=="confirmed"))
    return {...view,question:{code:"unverified-section-datums",scope:id,buildings,evidence:references(titles.map(t=>t.row))}};
  const missingDatum=(datum,candidate)=>({...view,question:{
    code:"missingDatum",scope:id,datumId:datum?.id??null,buildings,
    evidence:references(candidate?[candidate.guide,candidate.note]:titles.map(t=>t.row)),
  }});
  const b=known.find(l=>l.aboveBaseM===0),base=b&&actual.values.get(b.id.split(":")[1]);
  if(!base?.length) return missingDatum(b);
  const proved=[];
  if(base.length===1){
    const baseY=base[0].guide.p10[1];
    for(const old of known){
      const candidates=actual.values.get(old.id.split(":")[1]);
      if(!candidates?.length) return missingDatum(old);
      if(candidates.length!==1)break;
      const t=candidates[0],y=t.guide.p10[1], geometric=(y-baseY)*k;
      if(t.value===null) return missingDatum(old,t);
      if(!n(t.value,old.elevationM)||!n(geometric,old.aboveBaseM))break;
      const dimensionRows=old.aboveBaseM===0?[]:actual.dimensions.filter(d=>
        n(Math.min(d.p13[1],d.p14[1]),baseY)&&n(Math.max(d.p13[1],d.p14[1]),y));
      if(dimensionRows.some(d=>metricLabel(d.text)!==null&&!n(metricLabel(d.text),geometric)))break;
      proved.push({id:old.id,elevationM:t.value,aboveBaseM:old.aboveBaseM,
        witnesses:[...references([t.guide,t.note,...dimensionRows]),...old.witnesses]});
    }
  }
  if(proved.length!==known.length)return {...view,question:{code:"section-datum-conflict",scope:id,buildings,evidence:references(titles.map(t=>t.row))}};
  return {...view,building,status:"confirmed",levels:proved};
}

export {examine,metricLabel};
