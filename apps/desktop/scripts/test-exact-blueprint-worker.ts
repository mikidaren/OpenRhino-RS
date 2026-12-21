/** Run on a production build, not the Vite dev alias:
 * TOMO_BROWSER_TOOLS=/path/to/node_modules node scripts/test-exact-blueprint-worker.ts [dist]
 * Browser tools: playwright-core and @sparticuz/chromium, external to app deps.
 */
import assert from "node:assert/strict";
import {createServer} from "node:http";
import {createRequire} from "node:module";
import {readFile,readdir} from "node:fs/promises";
import {extname,resolve} from "node:path";
import type {BlueprintGraph,EvaluationResult} from "../src/types/blueprint";

const tools=process.env.TOMO_BROWSER_TOOLS;
assert(tools,"Set TOMO_BROWSER_TOOLS to a Node modules directory with the browser tools");
const require=requireFromTools(tools);
function requireFromTools(path:string){return createRequire(resolve(path,"../.tomo-browser-tools.cjs"));}
const chromium=require("@sparticuz/chromium");
const {chromium:playwright}=require("playwright-core");
const dir=resolve(process.argv[2]??"dist");
const workers=(await readdir(resolve(dir,"assets"))).filter(name=>/^evaluation\.worker-.*\.js$/.test(name));
assert.equal(workers.length,1,"A single current production evaluation worker is required");

const server=createServer(async(req,res)=>{
  try{
    if(req.url==="/"){res.setHeader("Content-Type","text/html");res.end("<!doctype html><title>TOMO3D Blueprint worker proof</title>");return;}
    const route=new URL(req.url??"/","http://localhost").pathname;
    assert.match(route,/^\/assets\/[\w.-]+$/);
    const mime=extname(route)===".wasm"?"application/wasm":"text/javascript";
    res.setHeader("Content-Type",mime);res.end(await readFile(dir+route));
  }catch{res.statusCode=404;res.end();}
});
await new Promise<void>(done=>server.listen(0,"127.0.0.1",done));
const address=server.address();
assert(address&&typeof address!=="string");

// Port of grasshopperLivePreview.test.ts groups 1 and 4: draft has a
// Grasshopper data wire only, no output component, event, or execution wires.
const oldGraph:BlueprintGraph={version:"1.0",name:"saved Grasshopper-style data graph",description:"no Exec",
  nodes:[
    {id:"slider",kind:"input.float_slider",position:[0,0],params:{value:{kind:"Float",value:16}}},
    {id:"box",kind:"solid.box",position:[160,0],params:{}},
    {id:"move",kind:"transform.move",position:[320,0],params:{offset:{kind:"Vec3",value:{x:5,y:0,z:0}}}},
  ],
  wires:[
    {id:"width",from_node:"slider",from_pin:"value",to_node:"box",to_pin:"width"},
    {id:"body",from_node:"box",from_pin:"geometry",to_node:"move",to_pin:"geometry"},
  ],
};
const second=JSON.parse(JSON.stringify(oldGraph)) as BlueprintGraph; // durable graph, not a mesh snapshot
second.nodes[0].params.value={kind:"Float",value:10};
const bodyOf=(result:EvaluationResult,width:number)=>{
  assert.deepEqual(result.diagnostics,[]);
  assert.equal(result.meshes.length,1,"Only the terminal Rust body is previewed, not its consumed operand");
  const [body]=result.meshes;
  assert.deepEqual(result.exactBlueprint,{complete:true,pins:[{node:"move",port:"geometry",status:"ready"}],
    visuals:[{entityId:body.id,node:"move",port:"geometry"}]});
  assert.equal(body.bakeSource,undefined,"Renderer cache is not authoring authority");
  // Measure bounds of Rust's derived renderer cache, not triangle indices,
  // tessellation density, TS mesh names, or other fake modelling details.
  const xs=body.positions.map(point=>point[0]);
  assert(xs.length&&xs.every(Number.isFinite));
  const endpoints=[Math.min(...xs),Math.max(...xs)];
  assert.deepEqual(endpoints,[5-width/2,5+width/2]);
  return endpoints;
};

try{
  const browser=await playwright.launch({executablePath:await chromium.executablePath(),headless:true,args:chromium.args});
  try{
    const page=await browser.newPage();
    await page.goto(`http://127.0.0.1:${address.port}/`);
    const [initial,updated]=await page.evaluate(async({worker,original,edited}:{
      worker:string;original:BlueprintGraph;edited:BlueprintGraph;
    })=>{
      const channel=new Worker("/assets/"+worker,{type:"module"});
      try{
        const evaluate=(graph:BlueprintGraph)=>new Promise<EvaluationResult>((ok,bad)=>{
          const timeout=setTimeout(()=>bad(Error("Timed out waiting for actual Rust Blueprint Worker")),20000);
          channel.onmessage=({data})=>{clearTimeout(timeout);if(data.result)ok(data.result);else bad(Error(data.error));};
          channel.onerror=event=>{clearTimeout(timeout);bad(Error(event.message));};
          channel.postMessage(graph);
        });
        return [await evaluate(original),await evaluate(edited)];
      }finally{channel.terminate();}
    },{worker:workers[0],original:oldGraph,edited:second});
    console.log(JSON.stringify({worker:workers[0],before:bodyOf(initial,16),after:bodyOf(updated,10)}));
  }finally{await browser.close();}
}finally{server.close();}
