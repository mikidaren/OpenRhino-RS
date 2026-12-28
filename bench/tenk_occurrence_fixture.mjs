// Generate generic physical B-Rep building arrays through the *shipped* native
// session WASM, never a JS-authored fake checkpoint. Use the same three immutable
// seed files for baseline and candidate browser runs.
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {pathToFileURL} from "node:url";
const [generatedDir,outDir]=process.argv.slice(2);
assert(generatedDir&&outDir,"Usage: node bench/tenk_occurrence_fixture.mjs GENERATED_DIR OUTPUT_DIR");
const dir=path.resolve(generatedDir),out=path.resolve(outDir);
fs.mkdirSync(out,{recursive:true});
for(const name of ["building-1000.json","building-5000.json","building-10000.json","manifest.json"])
  assert(!fs.existsSync(path.join(out,name)),`Refusing to overwrite ${name}`);
const wasmBytes=fs.readFileSync(path.join(dir,"prism_bg.wasm"));
const module=await import(pathToFileURL(path.join(dir,"prism.js")).href);
await module.default({module_or_path:wasmBytes});
const sha=data=>createHash("sha256").update(data).digest("hex");
const uid=i=>`00000000-0000-4000-8000-${i.toString(16).padStart(12,"0")}`;
const xyz=([x,y,z])=>({x,y,z});
const placement=origin=>({origin:xyz(origin),x_axis:xyz([1,0,0]),y_axis:xyz([0,1,0]),normal:xyz([0,0,1])});
const matrix=([x,y,z])=>[[1,0,0,x],[0,1,0,y],[0,0,1,z],[0,0,0,1]];
const edit=(kind,edit)=>({type:"document_edit",edit:{kind,edit}});
const rootLayer=uid(1),componentLayer=uid(2),sentinelLayer=uid(3);
const layer=(id,name,parent,color)=>({id,name,parent,material:null,color,plot_color:[0,0,0,0],
  plot_weight_mm:.25,visible:true,locked:false,expanded:true});
const types=[["Column",[.5,.5,3.2]],["Beam",[6,.5,.6]],["Window",[1.8,.3,1.2]],["Door",[1.4,.3,2.2]]];
const manifest={schema:"tomo.tenk.occurrence-fixtures/1",wasmSha256:sha(wasmBytes),fixtures:[]};
for(const count of [1000,5000,10000]){
  let revision=0;
  const documentId=`tenk-seed-${count}`;
  const send=(op,extra={},id=documentId,expected=revision)=>{
    const reply=JSON.parse(module.session_command_v2(JSON.stringify({
      protocolVersion:2,documentId:id,op,...(["open","stage_open"].includes(op)?{}:{expectedRevision:expected}),...extra
    })));
    assert(reply.ok,JSON.stringify({op,id,error:reply.error}));
    if(id===documentId)revision=reply.revision;
    return reply;
  };
  const execute=command=>send("execute",{command});
  const box=(i,name,origin,dims,target)=>execute(edit("create_on_layer",{
    object_id:uid(i),layer:target,geometry:{type:"box",id:name,placement:placement(origin),width:dims[0],depth:dims[1],height:dims[2]}
  }));
  send("open");
  execute(edit("initialize",layer(rootLayer,"Building array",null,[126,152,181,0])));
  execute(edit("layer",[
    {kind:"create",layer:layer(componentLayer,"Repeated components",rootLayer,[145,158,170,0])},
    {kind:"create",layer:layer(sentinelLayer,"Sentinels",rootLayer,[210,152,94,0])}
  ]));
  types.forEach(([name,dims],i)=>box(10+i,`prototype-${name.toLowerCase()}`,[0,0,0],dims,componentLayer));
  // Loose independent native wall and slab, clear of the array for actual UI edit.
  box(14,"sentinel-wall",[-20,0,0],[6,.6,3.2],sentinelLayer);
  box(15,"sentinel-slab",[-20,10,0],[6,5,.3],sentinelLayer);
  const blocks=types.map(([name],i)=>{
    const def=uid(100+i),model_objects=[uid(10+i)];
    return {definition:{id:def,name,description:"Shared building component",url:"",url_tag:"",units:4,
      metres_per_unit:1,custom_unit_name:"",members:model_objects},model_objects,instances:[]};
  });
  const floorGroups=[];
  let highPick;
  for(let n=0;n<count;n++){
    const floor=Math.floor(n/500),cell=n%500,i=n%types.length;
    const origin=[(cell%25)*8,Math.floor(cell/25)*8,floor*4];
    const block=blocks[i],id=uid(1000+n),name=`${types[i][0]} ${n+1}`;
    const transform=matrix(origin);
    block.instances.push({id,name,owner:{kind:"model"},mode:"normal",definition:block.definition.id,
      layer:componentLayer,material:null,material_source:"layer",native_transform:transform,metre_transform:transform});
    if(!floorGroups[floor])floorGroups[floor]={id:uid(40000+floor),name:`Floor ${floor+1}`,members:[]};
    floorGroups[floor].members.push(id);
    if(n===count-1){
      const dims=types[i][1];
      highPick={rootId:id,memberId:uid(10+i),originM:origin,topPickM:[origin[0]+dims[0]/2,origin[1]+dims[1]/2,origin[2]+dims[2]],floor};
    }
  }
  execute(edit("block",{operation:"assemble_blocks",blocks,groups:floorGroups}));
  const read=(id=documentId)=>send("read",{chordTolerance:.001},id).result;
  const live=read(),g=live.documentGraph;
  assert.equal(g.status,"ready");assert.equal(g.instances.length,count);assert.equal(g.definitions.length,4);
  assert.equal(g.definitionViews.length,4);assert.equal(g.groups.length,count/500);
  assert.equal(live.views.length,2);assert.deepEqual(live.views.map(v=>v.entityId).sort(),["sentinel-slab","sentinel-wall"]);
  assert(live.views.every(v=>v.display.kind==="body"&&v.display.status==="ready"));
  assert(g.definitionViews.every(v=>v.view.display.kind==="body"&&v.view.display.status==="ready"));
  assert.deepEqual(g.instances.map(v=>v.id).sort(),Array.from({length:count},(_,i)=>uid(1000+i)).sort());
  assert.equal(g.groups.reduce((n,row)=>n+row.members.length,0),count);
  const archive=send("checkpoint").result.archive,seed={kernelRevision:revision,kernelCheckpoint:archive};
  const coldId=documentId+"-cold",cold=send("stage_open",{archive},coldId);
  assert.equal(cold.revision,revision);
  const reopened=read(coldId);
  assert.deepEqual(reopened.documentGraph,g);
  assert.deepEqual(reopened.views,live.views);
  assert.equal(send("checkpoint",{},coldId).result.archive,archive);
  const name=`building-${count}.json`,encoded=JSON.stringify(seed);
  fs.writeFileSync(path.join(out,name),encoded,{flag:"wx"});
  manifest.fixtures.push({count,file:name,seedSha256:sha(encoded),checkpointSha256:sha(archive),revision,
    expectedInstances:count,definitionViews:4,looseViews:2,expectedGrid:{columns:25,rows:20,floors:count/500,spacingM:8,floorHeightM:4},
    hideLayer:"Repeated components",activeLayer:"Sentinels",highPick,
    editTarget:{entityId:"sentinel-wall",topPickM:[-17,.3,3.2],deltaM:[0,2,0]},
    scope:"actual native WASM authored regular generic boxes, linked definition instances and floor groups; no competition data"});
  send("close",{},coldId);send("close");
  console.log(count,"native roots; four shared views; two loose bodies; cold checkpoint",sha(archive));
}
fs.writeFileSync(path.join(out,"manifest.json"),JSON.stringify(manifest,null,2)+"\n",{flag:"wx"});
