#!/usr/bin/env node
/**
 * Fixed, public architectural workbench benchmark. No mesh or checkpoint
 * synthesis: stock geometry is authored by the production native Rust API
 * (WASM or CLI), and the actual native body records are passed unchanged to
 * the ordinary structured native import transaction for names/layers/groups.
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {createHash} from "node:crypto";
import {fileURLToPath, pathToFileURL} from "node:url";
import {spawnSync} from "node:child_process";

const ROOT=fileURLToPath(new URL("..",import.meta.url));
const opts={};
for(let i=2;i<process.argv.length;i+=2){
  const k=process.argv[i],v=process.argv[i+1];
  assert(["--out","--cli","--wasm-dir"].includes(k)&&v,`Usage: node bench/b4_architecture_fixture.mjs --out NEW_DIR [--cli /path/to/tomo3d | --wasm-dir DIR]`);
  opts[k.slice(2)]=v;
}
assert(opts.out,"--out NEW_DIR required");
const out=path.resolve(opts.out);
fs.mkdirSync(out,{recursive:true});
for(const f of ["building-100.json","building-500.json","manifest.json"])assert(!fs.existsSync(path.join(out,f)),`Choose an empty output directory: ${out}`);
const scratch=fs.mkdtempSync(path.join(out,".native-"));
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const xyz=([x,y,z])=>({x,y,z});
const vec=p=>[p.x,p.y,p.z];
const add=(a,b)=>a.map((x,i)=>x+b[i]);
const mul=(a,s)=>a.map(x=>x*s);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const frame=(origin,x=[1,0,0],y=[0,1,0])=>({origin:xyz(origin),x_axis:xyz(x),y_axis:xyz(y),normal:xyz(cross(x,y))});
const world=(f,[u,v,w])=>add(vec(f.origin),add(mul(vec(f.x_axis),u),add(mul(vec(f.y_axis),v),mul(vec(f.normal),w))));
const direction=(f,p)=>add(mul(vec(f.x_axis),p[0]),add(mul(vec(f.y_axis),p[1]),mul(vec(f.normal),p[2])));
const uid=n=>`b4000000-0000-4000-8000-${n.toString(16).padStart(12,"0")}`;
const pad=n=>String(n).padStart(2,"0");
const rect=(x,y,w,h)=>[[x,y],[x+w,y],[x+w,y+h],[x,y+h]];
const ring=pts=>pts.map((start,i)=>({kind:"line",start,end:pts[(i+1)%pts.length]}));
const box=(id,pose,[width,depth,height])=>({type:"box",id,placement:pose,width,depth,height});
const extrusion=(id,pose,outer,holes,depth)=>({type:"extrude_profile",id,profile:{frame:pose,outer:ring(outer),holes:holes.map(ring)},displacement:xyz(mul(vec(pose.normal),depth))});
const categories=[
  ["columns","Columns",16,[167,180,191,0]],["beams","Beams",24,[135,157,176,0]],["slabs","Slabs",1,[179,179,171,0]],
  ["walls","Envelope walls",12,[186,156,130,0]],["core","Core partitions",4,[190,190,180,0]],
  ["frames","Window frames",36,[71,102,119,0]],["service","Service risers",1,[78,134,108,0]],["stairs","Stair flights",6,[183,172,160,0]],
];
const layer=(id,name,parent,color)=>({id,name,parent,material:null,color,plot_color:[0,0,0,0],plot_weight_mm:0.25,visible:true,locked:false,expanded:true});
const layers=[layer(uid(1),"Building",null,[160,160,160,0]),...categories.map(([,name,,color],i)=>layer(uid(10+i),name,uid(1),color))];
const layerFor=new Map(categories.map(([key],i)=>[key,layers[i+1].id]));

function recipe(levels){
  const components=[],groups=[];
  for(let floor=0;floor<levels;floor++){
    const prefix=`floor-${pad(floor+1)}`,base=floor*3.25,top=base+.25;
    const members=[];
    function addComponent(category,key,label,command){
      const id=`${prefix}-${key}`;
      const objectId=uid(1000+components.length);
      components.push({entityId:id,objectId,name:`Floor ${pad(floor+1)} ${label}`,category,command:command(id)});
      // Exterior rainwater/service riser has its own maintenance selection.
      if(category!=="service")members.push(objectId);
    }
    for(let r=0;r<4;r++)for(let c=0;c<4;c++){
      addComponent("columns",`column-${r+1}-${c+1}`,`Column ${r+1}-${c+1}`,id=>box(id,frame([4*c-.1875,4*r-.1875,top]),[.375,.375,3]));
    }
    for(let r=0;r<4;r++)for(let c=0;c<3;c++){
      addComponent("beams",`beam-x-${r+1}-${c+1}`,`Beam X ${r+1}-${c+1}`,id=>box(id,frame([4*c,4*r-.1875,base+2.75]),[4,.375,.5]));
    }
    for(let c=0;c<4;c++)for(let r=0;r<3;r++){
      addComponent("beams",`beam-y-${r+1}-${c+1}`,`Beam Y ${r+1}-${c+1}`,id=>box(id,frame([4*c-.1875,4*r,base+2.75]),[.375,4,.5]));
    }
    // The slab contains a genuine through-opening for the stair, not a
    // painted rectangle or detached display plane.
    addComponent("slabs","slab","Slab with stair opening",id=>extrusion(id,frame([0,0,base]),rect(-.5,-.5,13,13),[rect(4.125,4.125,3.625,1.625)],.25));
    for(const [side,origin,axis] of [
      ["south",[0,-.25,top],[1,0,0]],
      ["east",[12.25,0,top],[0,1,0]],
      ["north",[12,12.25,top],[-1,0,0]],
      ["west",[-.25,12,top],[0,-1,0]],
    ]){
      for(let bay=0;bay<3;bay++){
        const wall=frame(add(origin,mul(axis,4*bay)),axis,[0,0,1]);
        addComponent("walls",`wall-${side}-${bay+1}`,`Window wall ${side} ${bay+1}`,id=>extrusion(id,wall,rect(0,0,4,2.5),[rect(1,.5,2,1.5)],.25));
        for(const [part,at,size] of [
          ["left-jamb",[1,.5,.0625],[.125,1.5,.125]],
          ["right-jamb",[2.875,.5,.0625],[.125,1.5,.125]],
          ["head",[1.125,1.875,.0625],[1.75,.125,.125]],
        ]){
          const fp=frame(world(wall,at),vec(wall.x_axis),vec(wall.y_axis));
          addComponent("frames",`frame-${side}-${bay+1}-${part}`,`Window frame ${side} ${bay+1} ${part}`,id=>box(id,fp,size));
        }
      }
    }
    // Four distinct partitions enclose the service/stair core.
    for(const [key,at,size] of [
      ["south",[4,4,top],[4,.25,2.5]],["north",[4,7.75,top],[4,.25,2.5]],
      ["west",[4,4.25,top],[.25,3.5,2.5]],["east",[7.75,4.25,top],[.25,3.5,2.5]],
    ])addComponent("core",`core-${key}`,`Core partition ${key}`,id=>box(id,frame(at),size));
    addComponent("service","service-riser","Service riser",id=>({type:"cylinder",id,placement:frame([-.75,-.75,top]),radius:.1875,height:3.25}));
    // A real 13-riser run, split into six independently closed stair
    // modules (five two-step modules and a final three-step module).
    let riseIndex=0;
    for(let i=0;i<6;i++){
      const n=i===5?3:2,tread=.25,rise=.25;
      const pts=[[0,0],[n*tread,0],[n*tread,n*rise]];
      for(let k=n;k>=1;k--){
        pts.push([(k-1)*tread,k*rise]);
        if(k>1)pts.push([(k-1)*tread,(k-1)*rise]);
      }
      const pose=frame([4.25+riseIndex*tread,5.5,top+riseIndex*rise],[1,0,0],[0,0,1]);
      addComponent("stairs",`stair-module-${i+1}`,`Stair module ${i+1}`,id=>extrusion(id,pose,pts,[],1.25));
      riseIndex+=n;
    }
    assert.equal(riseIndex,13);
    assert.equal(components.length,(floor+1)*100);
    assert.equal(members.length,99);
    groups.push({id:uid(900+floor),name:`Floor ${pad(floor+1)} building components`,members});
  }
  const graph={schema:"tomo.document-graph/1",unit_system:4,metres_per_unit:1,source_omissions:[],layers,materials:[],groups,definitions:[],
    objects:components.map(c=>({id:c.objectId,name:c.name,owner:{kind:"model"},mode:"normal",layer:layerFor.get(c.category),material:null,material_source:"layer",geometry:{kind:"session_entity",id:c.entityId}})),
    instances:[]};
  return {components,graph};
}

function runCLI(args){
  const r=spawnSync(path.resolve(opts.cli),args,{encoding:"utf8",maxBuffer:32*1024*1024});
  assert.equal(r.status,0,`Native CLI failed: ${r.stderr||r.stdout||r.error}`);
  return r.stdout;
}
let engine, invoke;
if(opts.cli){
  engine={kind:"native-cli",binarySha256:sha(fs.readFileSync(path.resolve(opts.cli)))};
  invoke=async (label,commands)=>{
    const file=path.join(scratch,`${label}-commands.json`),checkpoint=path.join(scratch,`${label}-native.json`);
    fs.writeFileSync(file,`{"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[${commands.join(",")}]}`);
    // CLI's kernel apply itself performs a strict cold reopen + entity and
    // graph equality before publishing any output.
    const receipt=JSON.parse(runCLI(["kernel","apply","--commands",file,"--checkpoint-out",checkpoint]));
    return {archive:fs.readFileSync(checkpoint,"utf8"),checkpoint,receipt};
  };
}else{
  const dir=path.resolve(opts["wasm-dir"]||path.join(ROOT,"apps/desktop/src/api/generated"));
  const js=path.join(dir,"prism.js"),wasm=path.join(dir,"prism_bg.wasm");
  assert(fs.existsSync(js)&&fs.existsSync(wasm),"Build production WASM first with npm run build in apps/desktop.");
  const {default:init,session_command_v2}=await import(pathToFileURL(js).href);
  const wasmBytes=fs.readFileSync(wasm);
  await init({module_or_path:wasmBytes});
  engine={kind:"production-native-wasm",wasmSha256:sha(wasmBytes)};
  const rpc=(doc,op,fields="",rev)=>{
    const request=`{"protocolVersion":2,"documentId":${JSON.stringify(doc)},"op":${JSON.stringify(op)}${rev===undefined?"":`,"expectedRevision":${rev}`}${fields}}`;
    const result=JSON.parse(session_command_v2(request));
    assert(result.ok,`Native ${doc} ${op}: ${JSON.stringify(result.error)}`);
    return result;
  };
  invoke=async(label,commands)=>{
    rpc(label,"open");
    let rev=0;
    for(const command of commands)rev=rpc(label,"execute",`,"command":${command}`,rev).revision;
    const archive=rpc(label,"checkpoint","",rev).result.archive;
    rpc(label,"close","",rev);
    return {archive,revision:rev};
  };
  invoke.cold=async(label,archive,components)=>{
    const doc=`${label}-cold`;
    const stage=rpc(doc,"stage_open",`,"archive":${JSON.stringify(archive)}`);
    assert.equal(stage.revision,1);
    const read=rpc(doc,"read",`,"chordTolerance":0.001`,1).result;
    assert.equal(read.views.length,components);
    assert(read.views.every(v=>v.display.kind==="body"&&v.display.status==="ready"));
    const q=rpc(doc,"inspect_mass_properties","",1).result.report;
    assert.equal(q.rootCount,components);assert.equal(q.leafCount,components);
    assert.equal(q.coverage.volumeM3.available,components);
    assert(q.rows.every(r=>r.metrics.volumeM3.value>0));
    assert.equal(rpc(doc,"checkpoint","",1).result.archive,archive);
    rpc(doc,"close","",1);
    return {nativeColdReopen:true,closedBodyCount:q.coverage.volumeM3.available,quantityCount:q.coverage.volumeM3.available,
      volumeM3:q.totals.volumeM3.value,readyDisplayCount:read.views.length};
  };
}

function actualBodies(archiveText){
  const a=JSON.parse(archiveText);
  return a.current.map(i=>{
    const s=a.snapshots[i];
    if(a.schema==="tomo.session-history/7"){
      assert.equal(s.body?.schema,"tomo.brep/2");
      return {raw:JSON.stringify(s.body),body:s.body};
    }
    assert.equal(s.kind,"body");
    return {raw:s.archive,body:JSON.parse(s.archive)};
  });
}
function exactBBox(bodies){
  const min=[Infinity,Infinity,Infinity],max=[-Infinity,-Infinity,-Infinity];
  function expand(p){for(let i=0;i<3;i++){min[i]=Math.min(min[i],p[i]);max[i]=Math.max(max[i],p[i]);}}
  for(const b of bodies){
    assert(b.shells.some(s=>s.kind==="outer")&&!b.shells.some(s=>s.kind==="open"));
    assert(b.coedges.every(c=>c.twin!==null),"closed shell has a free boundary");
    assert(b.faces.every(f=>["plane","cylinder","extruded_surface"].includes(f.surface.kind)),`Unexpected benchmark support ${b.id}`);
    for(const v of b.vertices)expand(world(b.placement,vec(v.position)));
    // A native complete circle has extrema beyond its seam vertex. Compute
    // exact world cardinal extrema from its actual master, not display mesh.
    for(const edge of b.edges){
      if(edge.curve.kind!=="circle")continue;
      const c=edge.curve;
      const center=world(b.placement,vec(c.frame.origin));
      const x=direction(b.placement,vec(c.frame.x_axis)),y=direction(b.placement,vec(c.frame.y_axis));
      const radius=x.map((v,i)=>c.radius*Math.hypot(v,y[i]));
      expand(center.map((v,i)=>v-radius[i]));expand(center.map((v,i)=>v+radius[i]));
    }
  }
  return {min,max};
}
function compareGraph(a,expected){
  const p=JSON.parse(a);
  assert.equal(p.revision,1);assert.equal(p.cursor,1);assert.equal(p.edits.length,1);
  const document=p.edits[0].document;
  if(p.schema==="tomo.session-history/7"){
    // Exactly one initial graph transaction, so no prior rows/removals exist.
    const graph={...document.initial};
    for(const name of ["layers","materials","groups","definitions","objects","instances"]){
      const patch=document[name]??{};
      assert(!(patch.remove?.length)&&!patch.order,"unexpected compact initial graph reorder/removal");
      graph[name]=patch.upsert??[];
    }
    assert.deepEqual(graph,expected);
  }else assert.deepEqual(document,expected);
}
const fixtures={};
try{
  for(const levels of [1,5]){
    const count=100*levels,label=`building-${count}`;
    const {components,graph}=recipe(levels);
    const commands=components.map(c=>JSON.stringify(c.command));
    const author=await invoke(`${label}-authoring`,commands);
    const parts=actualBodies(author.archive);
    assert.equal(parts.length,count);
    const bodies=parts.map(p=>p.body);
    const actualById=new Map(parts.map(p=>[p.body.id,p]));
    assert(components.every(c=>actualById.has(c.entityId)));
    for(const c of components.filter(c=>["walls","slabs"].includes(c.category))){
      assert.equal(actualById.get(c.entityId).body.faces.filter(f=>f.inner_loops.length===1).length,2,`Missing actual through-opening ${c.entityId}`);
    }
    const bboxM=exactBBox(bodies);
    assert.deepEqual(bboxM,{min:[-.9375,-.9375,0],max:[12.5,12.5,levels*3.25+.25]});
    // Transfer the exact native geometry JSON byte strings unchanged; only
    // create the graph from our public fixture recipe. Import itself checks
    // all source entities/topology and binds their actual native IDs.
    const graphWire=JSON.stringify(graph);
    const rawCommand=`{"type":"import_exchange_document","graph":${graphWire},"entities":[${parts.map(p=>`{"kind":"body","body":${p.raw}}`).join(",")}]}`;
    const native=await invoke(`${label}-document`,[rawCommand]);
    compareGraph(native.archive,graph);
    const imported=actualBodies(native.archive);
    assert.equal(imported.length,count);
    assert(imported.every(p=>actualById.get(p.body.id).raw===p.raw),"Native import altered the authored geometry");
    let proof;
    if(invoke.cold)proof=await invoke.cold(label,native.archive,count);
    else{
      // CLI publication is strictly cold validated; use actual native BOQ
      // to confirm the model's closed-solid, quantity and root counts.
      assert.equal(native.receipt.body_count,count);
      assert.equal(native.receipt.curve_count,0);assert.equal(native.receipt.point_count,0);
      proof={closedBodyCount:count,nativeColdReopen:true};
      if(Buffer.byteLength(native.archive)<=8*1024*1024){
        const q=JSON.parse(runCLI(["boq",native.checkpoint,"--workbench","--unit","m","--format","json"]));
        assert.equal(q.rootCount,count);assert.equal(q.leafCount,count);assert.equal(q.coverage.volumeM3.available,count);
        proof.quantityCount=q.coverage.volumeM3.available;proof.volumeM3=q.totals.volume.value;
      }else{
        proof.quantityNote="CLI BOQ input is bounded to 8 MiB; production WASM inspection checks all component volumes.";
      }
    }
    // Independent design check: gross component volume (not a Boolean
    // union or structural quantity) including the actual slab/window holes.
    const expectedVolumeM3=levels*(16*.375*.375*3+24*4*.375*.5+(13*13-3.625*1.625)*.25+
      12*(4*2.5-2*1.5)*.25+(2*4+2*3.5)*.25*2.5+
      12*(2*.125*1.5*.125+1.75*.125*.125)+Math.PI*.1875**2*3.25+
      (5*3+6)*.25*.25*1.25);
    if(proof.volumeM3!==undefined)assert(Math.abs(proof.volumeM3-expectedVolumeM3)<1e-8,`Native/design volume mismatch: ${proof.volumeM3} vs ${expectedVolumeM3}`);
    const seed={kernelRevision:1,kernelCheckpoint:native.archive};
    const seedBytes=Buffer.from(JSON.stringify(seed));
    const file=`${label}.json`;
    fs.writeFileSync(path.join(out,file),seedBytes);
    const edit=components.find(c=>c.entityId===`floor-${pad(levels)}-service-riser`);
    fixtures[String(count)]={file,components:count,levels,rootCount:count,leafCount:count,layerCount:layers.length,groupCount:levels,
      groupMemberCountPerFloor:99,activeLayer:"Columns",bboxM,
      categoryCounts:Object.fromEntries(categories.map(([key,,n])=>[key,n*levels])),
      piercedPanelCount:12*levels,holedSlabCount:levels,expectedGrossComponentVolumeM3:expectedVolumeM3,checkpointBytes:Buffer.byteLength(native.archive),checkpointSha256:sha(native.archive),
      seedBytes:seedBytes.length,seedSha256:sha(seedBytes),recipeSha256:sha(JSON.stringify({commands,graph})),
      editTarget:{entityId:edit.entityId,objectId:edit.objectId,name:edit.name,topPickM:[-.75,-.75,levels*3.25+.25],deltaM:[-.5,0,0]},proof};
    console.log(`${label}: ${count} native closed solids / ${levels} levels / ${seedBytes.length} seed bytes / ${fixtures[String(count)].checkpointSha256}`);
  }
  const head=spawnSync("git",["-C",ROOT,"rev-parse","HEAD"],{encoding:"utf8"});
  const manifest={schema:"tomo.benchmark.architecture/1",model:"Fixed public modular building: no customer plans; one and five identical 100-component architectural levels (separately named native objects)",engine,sourceHead:head.stdout.trim(),activeLayer:"Columns",units:"m",bboxSemantics:"Native placed vertices and analytic circle extrema, not tessellated bounds",fixtures};
  fs.writeFileSync(path.join(out,"manifest.json"),JSON.stringify(manifest,null,2)+"\n");
}finally{
  // Native intermediate checkpoints/commands are generated artifacts and
  // discarded after publishing the reproducible final seed/manifest.
  fs.rmSync(scratch,{recursive:true,force:true});
}
