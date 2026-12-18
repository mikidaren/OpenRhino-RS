#!/usr/bin/env node
/* Reuse the official stock product build. No rebuild:
 * EXPECTED_WASM_SHA256=<generated prism_bg.wasm SHA> node p2-planar-distance-ui-runtime.cjs <dist> <out>
 * Optional runtime overrides: PLAYWRIGHT_MODULE, CHROMIUM_PATH, and paired
 * EXPECTED_PRODUCT_SHA/EXPECTED_PRODUCT_TREE (also pinned by the workflow).
 * PROVE_PLANAR_DUPLICATE_JSON=1 enables the post-parser negative UI case. */
const fs=require("node:fs/promises");
const path=require("node:path");
const http=require("node:http");
const assert=require("node:assert/strict");
const {createHash}=require("node:crypto");
const selectedCommit=process.env.EXPECTED_PRODUCT_SHA, selectedTree=process.env.EXPECTED_PRODUCT_TREE;
assert.equal(!!selectedCommit,!!selectedTree,"Override stock product SHA and tree together");
const product={commit:selectedCommit||"671ad20b3ead127dd99014320d0c1cbdb71a4bf7",
  tree:selectedTree||"80adf627bb2de99841675ce74c89f7d63d3cf269"};
assert.match(product.commit,/^[0-9a-f]{40}$/);
assert.match(product.tree,/^[0-9a-f]{40}$/);
const [distArg,outArg]=process.argv.slice(2);
assert.ok(distArg&&outArg,"Usage: node p2-planar-distance-ui-runtime.cjs <dist> <out>");
const dist=path.resolve(distArg),out=path.resolve(outArg),expected=process.env.EXPECTED_WASM_SHA256;
assert.match(expected??"",/^[0-9a-f]{64}$/,"Supply SHA256 of the official generated stock WASM");
const sha=data=>createHash("sha256").update(data).digest("hex");
const receipt={...product,wasmSha:expected};
const check=(name,data)=>console.log(JSON.stringify({phase:name,...data}));

function playwright(){
  for(const id of [process.env.PLAYWRIGHT_MODULE,"playwright","playwright-core"]) if(id){
    try{return require(id);}catch(err){if(err.code!=="MODULE_NOT_FOUND")throw err;}
  }
  throw Error("Install pinned Playwright Chromium or set PLAYWRIGHT_MODULE");
}
async function serverForStockDist(){
  const index=await fs.readFile(path.join(dist,"index.html"));
  receipt.stockIndexSha=sha(index);
  const ref=/<script\b[^>]*\bsrc=["']([^"']*\/assets\/[^"']+\.js)["']/.exec(index.toString());
  assert.ok(ref,"Missing Vite stock module entry");
  const base=new URL(ref[1],"http://local/").pathname.split("/assets/")[0]+"/";
  const names=(await fs.readdir(path.join(dist,"assets"))).filter(name=>/^prism_bg-.*\.wasm$/.test(name));
  assert.equal(names.length,1,"Require one verified stock Rust WASM module");
  assert.equal(sha(await fs.readFile(path.join(dist,"assets",names[0]))),expected);
  const mime={".js":"text/javascript",".css":"text/css",".wasm":"application/wasm",".html":"text/html",
    ".json":"application/json",".svg":"image/svg+xml",".png":"image/png",".ico":"image/x-icon"};
  const server=http.createServer(async(req,res)=>{
    try{
      const url=decodeURIComponent(new URL(req.url,"http://local").pathname);
      if(!url.startsWith(base))throw Error("outside stock base");
      const target=path.resolve(dist,url.slice(base.length)||"index.html");
      if(!target.startsWith(dist+path.sep))throw Error("outside stock dist");
      const bytes=await fs.readFile(target);
      res.writeHead(200,{"Content-Type":mime[path.extname(target)]||"application/octet-stream","Cache-Control":"no-store"});
      res.end(bytes);
    }catch{res.writeHead(404);res.end();}
  });
  await new Promise((ok,fail)=>server.listen(0,"127.0.0.1",ok).once("error",fail));
  return {server,url:"http://127.0.0.1:"+server.address().port+base};
}

const corners=[[0,0],[8,0],[8,6],[0,6]];
const holeCenters=[[2,2],[6,4]];
const profile={
  bodyId:"analytic-sheet",
  frame:{origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],normal:[0,0,1]},
  outer:corners.map((start,i)=>({type:"line",start,end:corners[(i+1)%corners.length]})),
  holes:holeCenters.map(center=>[{type:"arc",center,radius:0.5,startAngle:0,sweepAngle:-2*Math.PI}]),
};
function validateSavedProject(project){
  assert.equal(project.app,"TOMO3D");
  assert.equal(project.schemaVersion,"tomo3d.project.kernel-session/2");
  assert.equal(project.kernelRevision,1);
  assert.deepEqual(project.projectMetadata.meshes,[],"Do not persist a render mesh as geometry");
  assert.deepEqual(project.projectMetadata.curves,[]);
  const journal=JSON.parse(project.kernelCheckpoint);
  assert.equal(journal.schema,"tomo.session-replay/1");
  assert.equal(journal.revision,1);
  assert.equal(journal.entries.length,1,"One Rust edit, no annotation or distance write");
  const creation=JSON.parse(journal.entries[0].command);
  assert.equal(creation.type,"import_brep");
  const body=JSON.parse(creation.archive);
  assert.equal(body.schema,"tomo.brep/2");
  assert.equal(body.id,profile.bodyId);
  assert.deepEqual(["shells","faces","loops","edges","vertices","coedges"].map(k=>body[k].length),[1,1,3,8,8,8]);
  const [shell]=body.shells,[face]=body.faces;
  assert.equal(shell.kind,"open");
  assert.deepEqual(shell.faces,[face.id]);
  assert.equal(face.surface.kind,"plane");
  assert.notEqual(face.outer_loop,null);
  assert.equal(face.inner_loops.length,2);
  const loops=new Map(body.loops.map(l=>[l.id,l]));
  const coedges=new Map(body.coedges.map(c=>[c.id,c]));
  const edges=new Map(body.edges.map(e=>[e.id,e]));
  assert.ok(body.coedges.every(c=>c.twin==null),"Open sheet edges must remain free");
  const outer=loops.get(face.outer_loop).coedges.map(id=>coedges.get(id));
  assert.deepEqual(outer.map(c=>c.pcurve.kind),["line","line","line","line"]);
  const centers=face.inner_loops.map(id=>{
    const inner=loops.get(id).coedges.map(id=>coedges.get(id));
    assert.equal(inner.length,2,"Full analytic circle split at exact antipodes");
    const first=inner[0].pcurve.center;let angle=0;
    for(const c of inner){
      const pc=c.pcurve,edge=edges.get(c.edge);
      assert.equal(pc.kind,"arc");
      assert.equal(pc.radius,0.5);
      assert.equal(edge.curve.kind,"arc");
      assert.equal(edge.curve.radius,0.5);
      assert.deepEqual(pc.center,first);
      angle+=(pc.reversed?-1:1)*(pc.angles.max-pc.angles.min);
    }
    assert.ok(Math.abs(angle+2*Math.PI)<1e-12,"Preserve clockwise analytic trim");
    return first;
  });
  assert.deepEqual(centers.sort((a,b)=>a[0]-b[0]),holeCenters);
  return {bodyId:body.id,shellKind:shell.kind,faceCount:body.faces.length,innerLoops:centers,edgeCount:body.edges.length};
}

async function openPage(browser,url,label,contexts){
  const context=await browser.newContext({locale:"en-US",viewport:{width:1400,height:1100},acceptDownloads:true,
    storageState:{cookies:[],origins:[]},serviceWorkers:"block"});
  const page=await context.newPage(),errors=[],wasmHashes=[];
  contexts.push({label,context,page,errors,wasmHashes});
  page.on("pageerror",err=>errors.push(String(err)));
  page.on("response",response=>{
    if(response.ok()&&response.url().endsWith(".wasm"))
      wasmHashes.push(response.body().then(sha).catch(error=>String(error)));
  });
  const allowed=new URL(url).origin+"/";
  await page.route("**/*",route=>route.request().url().startsWith(allowed)?route.continue():route.abort());
  await page.addInitScript(()=>{
    const Actual=window.Worker;
    window.stockPlanarDistanceTape=[];
    window.Worker=class extends Actual {
      constructor(url,opts){
        super(url,opts);
        this.proof=String(url).includes("kernelSessionV2.worker");
        if(this.proof)this.addEventListener("message",event=>{
          if(typeof event.data?.output==="string") window.stockPlanarDistanceTape.push({d:"in",value:JSON.parse(event.data.output)});
        });
      }
      postMessage(message,...rest){
        if(this.proof&&typeof message?.input==="string") window.stockPlanarDistanceTape.push({d:"out",value:JSON.parse(message.input)});
        return super.postMessage(message,...rest);
      }
    };
  });
  await page.goto(url,{waitUntil:"domcontentloaded",timeout:35000});
  const canvas=page.locator("canvas[data-model-viewport]");
  const input=page.getByRole("textbox",{name:"Rhino command input"});
  await canvas.waitFor({timeout:30000});await input.waitFor();
  const history=page.locator(".command-bar__history .command-bar__log-text");
  const shown=pattern=>history.filter({hasText:pattern}).last().waitFor({state:"attached",timeout:26000});
  const submit=async line=>{
    await input.fill(line);
    assert.equal(await input.inputValue(),line,"Stock command bar must not rewrite explicit arguments");
    await input.press("Enter");
  };
  const tape=()=>page.evaluate(()=>window.stockPlanarDistanceTape);
  const receive=async(op,revision,documentId,kind,minIndex=0)=>{
    const value=await page.waitForFunction(({op,revision,documentId,kind,minIndex})=>
      window.stockPlanarDistanceTape.slice(minIndex).find(x=>x.d==="in"&&x.value.ok&&x.value.result?.op===op&&
        x.value.revision===revision&&(!documentId||x.value.documentId===documentId)&&
        (!kind||x.value.result.reply?.output?.kind===kind))?.value,
      {op,revision,documentId,kind,minIndex},{timeout:35000});
    return value.jsonValue();
  };
  const paint=()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  return {context,page,canvas,submit,tape,receive,shown,paint};
}
async function dump(label,tape){
  await fs.writeFile(path.join(out,label+".ndjson"),tape.map(item=>JSON.stringify(item)).join("\n")+"\n");
}
async function save(app,label,documentId){
  const first=(await app.tape()).length;
  const download=app.page.waitForEvent("download",{timeout:30000});
  const [,file]=await Promise.all([app.submit("Save"),download]);
  const bytes=await fs.readFile(await file.path()),project=JSON.parse(bytes),topology=validateSavedProject(project);
  assert.equal((await app.receive("checkpoint",1,documentId,undefined,first)).result.archive,project.kernelCheckpoint);
  await fs.writeFile(path.join(out,label+".tomo3d.json"),bytes);
  return {bytes,project,topology};
}

async function main(){
  await fs.mkdir(out,{recursive:true});
  const {server,url}=await serverForStockDist();
  const contexts=[];
  let browser;
  try{
    browser=await playwright().chromium.launch({executablePath:process.env.CHROMIUM_PATH||undefined,
      args:["--no-sandbox","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
    const a=await openPage(browser,url,"author",contexts);
    await a.submit("PlanarSrf "+JSON.stringify(profile));
    const made=await a.receive("planar_srf",1);
    const author=made.documentId;
    const read=await a.receive("read",1,author);
    await a.shown(/^Exact PlanarSrf: published\.$/);await a.paint();
    const writes=(await a.tape()).filter(e=>e.d==="out"&&e.value.op==="planar_srf");
    assert.deepEqual(writes.map(e=>e.value),[{protocolVersion:2,documentId:author,op:"planar_srf",expectedRevision:0,profile}]);
    assert.equal(made.result.reply.base_revision,0);
    assert.equal(made.result.reply.revision,1);
    assert.equal(read.result.views.length,1);
    const [view]=read.result.views;
    assert.equal(view.entityId,profile.bodyId);
    assert.equal(view.display.kind,"body");
    assert.equal(view.display.status,"ready");
    assert.ok(view.display.indices.length>0);
    assert.equal(new Set(view.display.triangleFaceIds).size,1);
    const saved=await save(a,"planar-two-holes",author);
    await a.canvas.screenshot({path:path.join(out,"opened-two-hole-sheet.png"),timeout:16000});
    await dump("author",await a.tape());
    receipt.planarSrf={author,revision:1,displayTriangles:view.display.indices.length/3,
      ...saved.topology,checkpointSha:sha(saved.project.kernelCheckpoint)};
    check("stock-planar-srf-saved",receipt.planarSrf);
    await a.context.close();

    const cold=await openPage(browser,url,"cold",contexts);
    await cold.page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
      name:"planar-two-holes.tomo3d.json",mimeType:"application/json",buffer:saved.bytes});
    const staged=await cold.receive("stage_open",1),documentId=staged.documentId;
    assert.notEqual(documentId,author);
    const restored=await cold.receive("read",1,documentId);
    await cold.shown(/^Opened project .*planar-two-holes\.tomo3d\.json/);await cold.paint();
    assert.equal(restored.result.undoDepth,1);assert.equal(restored.result.redoDepth,0);
    assert.deepEqual(restored.result.views,read.result.views);
    await cold.canvas.screenshot({path:path.join(out,"cold-two-hole-sheet.png"),timeout:16000});
    receipt.coldOpen={documentId,revision:1,undoDepth:1,identicalViews:true};
    check("stock-planar-srf-cold-open",receipt.coldOpen);

    const begin=(await cold.tape()).length;
    await cold.submit("Distance From=10,20,30 To=10,23,34");
    const measured=await cold.receive("execute",1,documentId,"distance",begin);
    await cold.shown(/^Exact Distance: .*\.?$/);
    assert.equal(measured.result.reply.base_revision,1);
    assert.equal(measured.result.reply.revision,1);
    assert.equal(measured.result.reply.output.metres,5);
    const measuredTape=(await cold.tape()).slice(begin);
    assert.deepEqual(measuredTape.filter(e=>e.d==="out").map(e=>e.value),
      [{protocolVersion:2,documentId,op:"execute",expectedRevision:1,
        command:{type:"distance",start:{x:10,y:20,z:30},end:{x:10,y:23,z:34}}}]);
    const after=await save(cold,"same-sheet-after-distance",documentId);
    assert.equal(after.project.kernelCheckpoint,saved.project.kernelCheckpoint);
    assert.deepEqual(after.topology,saved.topology);
    await dump("cold-and-distance",await cold.tape());
    receipt.namedDistance={documentId,metres:5,revision:1,checkpointByteIdentical:true,noCommittedEdit:true,noDisplayRead:true};
    check("stock-named-distance-no-authoring",receipt.namedDistance);

    // Enable only after the stock App actually owns the strict duplicate-key parser.
    if(process.env.PROVE_PLANAR_DUPLICATE_JSON==="1"){
      const count=(await cold.tape()).length;
      const raw=JSON.stringify(profile).replace('"bodyId":"analytic-sheet"','"bodyId":"duplicate-first","bodyId":"duplicate-second"');
      assert.notEqual(raw,JSON.stringify(profile));
      await cold.submit("PlanarSrf "+raw);
      await cold.shown(/^(?:Exact )?PlanarSrf: .*?(?:invalid analytic|duplicate|malformed)/i);
      await cold.paint();
      assert.deepEqual((await cold.tape()).slice(count).filter(e=>e.d==="out"),[],
        "A duplicate-key raw literal must not reach any Rust command port");
      const afterDuplicate=await save(cold,"same-sheet-after-duplicate-json",documentId);
      assert.equal(afterDuplicate.project.kernelCheckpoint,saved.project.kernelCheckpoint);
      receipt.duplicateJson={refusedWithoutSubmit:true,checkpointByteIdentical:true};
      check("stock-planar-srf-duplicate-json-refused",receipt.duplicateJson);
    }

    for(const {errors,wasmHashes} of contexts){
      assert.deepEqual(errors,[]);
      assert.deepEqual([...new Set(await Promise.all(wasmHashes))],[expected]);
    }
    await fs.writeFile(path.join(out,"result.json"),JSON.stringify(receipt,null,2)+"\n");
  }catch(error){
    for(const {label,page,errors} of contexts)if(!page.isClosed()){
      try{await dump(label+"-failure",await page.evaluate(()=>window.stockPlanarDistanceTape??[]));}catch(e){console.error(String(e));}
      try{await fs.writeFile(path.join(out,label+"-failure.body.txt"),await page.locator("body").innerText({timeout:4000}));}catch(e){console.error(String(e));}
      try{await page.screenshot({path:path.join(out,label+"-failure.png"),timeout:8000});}catch(e){console.error(String(e));}
      console.error(JSON.stringify({label,pageErrors:errors}));
    }
    throw error;
  }finally{
    try{await browser?.close();}
    finally{await new Promise(resolve=>server.close(resolve));}
  }
}
main().catch(error=>{console.error(error);process.exitCode=1;});
