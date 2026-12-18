#!/usr/bin/env node
/* Stock browser: node p2-loft-ui-runtime.cjs <dist> <out>.
 * PLAYWRIGHT_MODULE and CHROMIUM_PATH override installed Playwright Chromium.
 * Python + Pillow are only for a real screenshot-based STEP surface pick. */
const fs=require("node:fs/promises");
const http=require("node:http");
const path=require("node:path");
const assert=require("node:assert/strict");
const {createHash}=require("node:crypto");
const {execFileSync}=require("node:child_process");
const distArg=process.argv[2],outArg=process.argv[3];
assert.ok(distArg&&outArg,"Usage: node p2-loft-ui-runtime.cjs <dist> <out>");
const dist=path.resolve(distArg),out=path.resolve(outArg);
const expected=process.env.EXPECTED_WASM_SHA256||"ba0cd3aa9a545be8a8f084f68a8aff3a42ef02a324e56a5b3897169d7f739c13";
assert.match(expected,/^[0-9a-f]{64}$/);
let origin;
function browserModule(){
  for(const id of [process.env.PLAYWRIGHT_MODULE,"playwright-core","playwright"]) if(id){
    try{return require(id);}catch(e){if(e.code!=="MODULE_NOT_FOUND")throw e;}
  }
  throw Error("Install Playwright Chromium or set PLAYWRIGHT_MODULE");
}
async function serve(){
  const index=await fs.readFile(path.join(dist,"index.html"));
  const ref=/<script\b[^>]*\bsrc=["']([^"']*\/assets\/[^"']+\.js)["']/.exec(index.toString());
  assert.ok(ref,"Missing emitted Vite entry in stock index.html");
  const base=new URL(ref[1],"http://local/").pathname.split("/assets/")[0]+"/";
  const wasm=await fs.readdir(path.join(dist,"assets"));
  const candidates=wasm.filter(name=>/^prism_bg-.*\.wasm$/.test(name));
  assert.equal(candidates.length,1);
  assert.equal(sha(await fs.readFile(path.join(dist,"assets",candidates[0]))),expected);
  const mime={".js":"text/javascript",".css":"text/css",".wasm":"application/wasm",".html":"text/html",
    ".json":"application/json",".svg":"image/svg+xml",".png":"image/png",".ico":"image/x-icon"};
  const server=http.createServer(async(req,res)=>{
    try{
      const pathname=decodeURIComponent(new URL(req.url,"http://local").pathname);
      if(!pathname.startsWith(base))throw Error("outside stock base");
      const leaf=pathname.slice(base.length)||"index.html";
      const absolute=path.resolve(dist,leaf);
      if(!absolute.startsWith(dist+path.sep))throw Error("outside stock path");
      const bytes=await fs.readFile(absolute);
      res.writeHead(200,{"Content-Type":mime[path.extname(absolute)]||"application/octet-stream","Cache-Control":"no-store"});
      res.end(bytes);
    }catch{res.writeHead(404);res.end();}
  });
  await new Promise((resolve,reject)=>server.listen(0,"127.0.0.1",resolve).once("error",reject));
  origin="http://127.0.0.1:"+server.address().port+base;
  return server;
}
const sha=b=>createHash("sha256").update(b).digest("hex");
const topology=project=>{
  assert.equal(project.app,"TOMO3D");
  assert.equal(project.schemaVersion,"tomo3d.project.kernel-session/2");
  assert.equal(project.kernelRevision,1);
  assert.deepEqual(project.projectMetadata.meshes,[]);
  assert.deepEqual(project.projectMetadata.curves,[]);
  const archive=JSON.parse(project.kernelCheckpoint);
  assert.equal(archive.schema,"tomo.session-replay/1");
  assert.equal(archive.entries.length,1);assert.equal(archive.revision,1);
  const c=JSON.parse(archive.entries[0].command);
  assert.equal(c.type,"import_brep");
  const b=JSON.parse(c.archive);
  assert.equal(b.schema,"tomo.brep/2");assert.equal(b.id,"open-loft");
  assert.deepEqual(["shells","faces","loops","edges","vertices","coedges"].map(k=>b[k].length),[1,1,1,4,4,4]);
  assert.equal(b.shells[0].kind,"open");assert.ok(b.coedges.every(x=>x.twin==null));
  const support=b.faces[0].surface;
  assert.equal(support.kind,"nurbs_surface");
  const surface=support.surface,cp=surface.control_points;
  assert.deepEqual([surface.degree_u,surface.degree_v,surface.num_u,surface.num_v],[2,2,3,3]);
  assert.deepEqual(surface.knots_u,[0,0,0,1,1,1]);
  assert.deepEqual(surface.knots_v,[0,0,0,1,1,1]);
  assert.deepEqual(cp.map(point=>point.weight),[1,1,1,.75,.75,.75,1,1,1]);
  assert.deepEqual(cp.map(({pos:{x,y,z}})=>[x,y,z]),
    [[0,0,4],[0,2,2],[0,4,4],[2,0,3],[2,2,1],[2,4,3],[4,0,4],[4,2,2],[4,4,4]]);
  const bernstein=[.25,.5,.25],weights=cp.map((c,i)=>c.weight*bernstein[Math.floor(i/3)]*bernstein[i%3]);
  const sum=weights.reduce((a,b)=>a+b,0);
  const midpoint=["x","y","z"].map(k=>cp.reduce((v,c,i)=>v+weights[i]*c.pos[k],0)/sum);
  assert.ok(midpoint.every((v,i)=>Math.abs(v-[2,2,18/7][i])<1e-12),JSON.stringify(midpoint));
  return {b,midpoint};
};
async function main(){
  const fixture={bodyId:"open-loft",sections:[0,2,4].map((y,i)=>({
    degree:2,knots:[0,0,0,1,1,1],
    controlPoints:[0,2,4].map((x,j)=>({
      position:[x,y,(i===1?3:4)-(j===1?1:0)],weight:j===1?.75:1
    }))
  }))};
  const browser=await browserModule().chromium.launch({
    executablePath:process.env.CHROMIUM_PATH||undefined,
    args:["--no-sandbox","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  const pages=[];
  async function open(label){
    const ctx=await browser.newContext({locale:"en-US",viewport:{width:1400,height:1100},acceptDownloads:true,
      storageState:{cookies:[],origins:[]},serviceWorkers:"block"});
    const page=await ctx.newPage(),wasm=[],errors=[];
    pages.push({label,page,wasm,errors});
    page.on("pageerror",e=>errors.push(String(e)));
    page.on("response",r=>{if(r.ok()&&r.url().endsWith(".wasm"))wasm.push(r.body().then(sha));});
    const localOrigin=new URL(origin).origin+"/";
    await page.route("**/*",r=>r.request().url().startsWith(localOrigin)?r.continue():r.abort());
    await page.addInitScript(()=>{
      const Native=window.Worker;
      window.loftTape=[];
      window.Worker=class extends Native{
        constructor(url,opts){
          super(url,opts);
          this.proof=String(url).includes("kernelSessionV2.worker");
          if(this.proof)this.addEventListener("message",e=>{
            if(typeof e.data?.output==="string")window.loftTape.push({d:"in",value:JSON.parse(e.data.output)});
          });
        }
        postMessage(message,...rest){
          if(this.proof&&typeof message?.input==="string")window.loftTape.push({d:"out",value:JSON.parse(message.input)});
          return super.postMessage(message,...rest);
        }
      };
    });
    await page.goto(origin,{waitUntil:"domcontentloaded",timeout:35000});
    const canvas=page.locator("canvas[data-model-viewport]");
    const input=page.getByRole("textbox",{name:"Rhino command input"});
    await canvas.waitFor({timeout:30000});await input.waitFor();
    const history=page.locator(".command-bar__history .command-bar__log-text");
    const enter=async value=>{
      await input.fill(value);
      assert.equal(await input.inputValue(),value,"CommandBar changed complete input before Enter");
      await input.press("Enter");
    };
    const shown=(pattern,timeout=25000)=>history.filter({hasText:pattern}).last().waitFor({state:"attached",timeout});
    const nextPaint=()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    const tape=()=>page.evaluate(()=>window.loftTape);
    const receive=async(op,rev,doc,kind)=>{
      const h=await page.waitForFunction(({op,rev,doc,kind})=>window.loftTape.find(e=>e.d==="in"&&e.value.ok&&
        e.value.result?.op===op&&e.value.revision===rev&&(!doc||doc===e.value.documentId)&&
        (!kind||e.value.result.reply?.output?.kind===kind))?.value,{op,rev,doc,kind},{timeout:26000});
      return h.jsonValue();
    };
    return {ctx,page,canvas,enter,shown,nextPaint,tape,receive};
  }
  async function dump(label,tape){await fs.writeFile(out+"/"+label+".ndjson",tape.map(e=>JSON.stringify(e)).join("\n")+"\n");}
  // Only a small bright solid island is eligible; panning/grid shifts are not a pick target.
  const pixels="import json,sys\nfrom PIL import Image\nfrom collections import deque\na=Image.open(sys.argv[1]).convert(\"RGB\"); b=Image.open(sys.argv[2]).convert(\"RGB\")\nassert a.size==b.size\nw,h=a.size;p=a.load();q=b.load()\nchanged={(x,y) for y in range(int(.18*h),int(.87*h)) for x in range(int(.18*w),int(.82*w))\n  if min(q[x,y])>=203 and sum(abs(c-d) for c,d in zip(p[x,y],q[x,y]))>=35}\nclusters=[]\nwhile changed:\n  first=changed.pop(); queue=deque([first]); cluster=[first]\n  while queue:\n    x,y=queue.popleft()\n    for item in ((x-1,y),(x+1,y),(x,y-1),(x,y+1)):\n      if item in changed:\n        changed.remove(item);queue.append(item);cluster.append(item)\n  if 36<=len(cluster)<=.035*w*h:clusters.append(cluster)\ncandidates=[]\nfor g in sorted(clusters,key=len,reverse=True)[:4]:\n  cx=sum(x for x,y in g)/len(g);cy=sum(y for x,y in g)/len(g);cells=set(g)\n  middle=[(x,y) for x,y in g if all(q in cells for q in ((x-2,y),(x+2,y),(x,y-2),(x,y+2)))]\n  if middle:candidates.append(min(middle,key=lambda p:(p[0]-cx)**2+(p[1]-cy)**2))\nprint(json.dumps({\"size\":[w,h],\"candidates\":candidates,\"clusters\":[len(g) for g in sorted(clusters,key=len,reverse=True)[:4]]}))\n";
  try{
    const a=await open("author");
    await a.enter("Top");await a.nextPaint();
    // Real viewport pan before both reference frames keeps this small roof off the center help overlay.
    const pane=await a.canvas.boundingBox(), x=pane.x+pane.width*.58, y=pane.y+pane.height*.61;
    await a.page.mouse.move(x,y);await a.page.mouse.down({button:"right"});
    await a.page.mouse.move(x+150,y+70,{steps:8});await a.page.mouse.up({button:"right"});
    await a.page.waitForTimeout(850);await a.nextPaint();
    await a.canvas.screenshot({path:out+"/top-before.png",timeout:16000});
    await a.enter("Loft "+JSON.stringify(fixture));
    const created=await a.receive("loft_sections",1),author=created.documentId;
    const rendered=await a.receive("read",1,author);
    await a.shown(/^Exact Loft: published\.$/);
    await a.nextPaint();
    const request=(await a.tape()).filter(e=>e.d==="out"&&e.value.op==="loft_sections");
    assert.equal(request.length,1);assert.deepEqual(request[0].value.loft,fixture);
    assert.equal(rendered.result.views.length,1);
    const view=rendered.result.views[0];
    assert.equal(view.entityId,"open-loft");assert.equal(view.display.kind,"body");assert.equal(view.display.status,"ready");
    assert.equal(new Set(view.display.triangleFaceIds).size,1);
    await a.canvas.screenshot({path:out+"/top-loft.png",timeout:16000});
    assert.ok(view.display.indices.length>0);
    console.log(JSON.stringify({phase:"complete-command-line-input-loft",author,revision:1,entity:view.entityId,readyTriangles:view.display.indices.length/3}));
    const download=a.page.waitForEvent("download",{timeout:30000});
    const [,file]=await Promise.all([a.enter("Save"),download]);
    const bytes=await fs.readFile(await file.path()),saved=JSON.parse(bytes),{b,midpoint}=topology(saved);
    assert.equal((await a.receive("checkpoint",1,author)).result.archive,saved.kernelCheckpoint);
    await fs.writeFile(out+"/open-loft.tomo3d.json",bytes);
    await dump("author",await a.tape());

    const cold=await open("cold");
    await cold.page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
      name:"open-loft.tomo3d.json",mimeType:"application/json",buffer:bytes});
    const stage=await cold.receive("stage_open",1),restored=await cold.receive("read",1,stage.documentId);
    await cold.shown(/^Opened project .*open-loft\.tomo3d\.json/);await cold.nextPaint();
    assert.notEqual(stage.documentId,author);
    assert.equal(restored.result.undoDepth,1);
    assert.deepEqual(JSON.parse(JSON.stringify(restored.result.views)),JSON.parse(JSON.stringify(rendered.result.views)));
    await dump("cold",await cold.tape());
    await cold.canvas.screenshot({path:out+"/cold.png",timeout:16000});
    await cold.ctx.close();
    console.log(JSON.stringify({phase:"loft-save-cold-open",author,restored:stage.documentId,revision:1,
      shell:b.shells[0].kind,faces:b.faces.length,edges:b.edges.length,midpoint,sha256:sha(bytes)}));

    await a.page.bringToFront();
    const image=JSON.parse(execFileSync("python3",["-c",pixels,out+"/top-before.png",out+"/top-loft.png"],{encoding:"utf8"}));
    const rect=await a.canvas.boundingBox();
    let picked=false;
    for(const [x,y] of image.candidates.slice(0,4)){
      const p={x:rect.x+x*rect.width/image.size[0],y:rect.y+y*rect.height/image.size[1]};
      const hit=await a.page.evaluate(({x,y})=>document.elementFromPoint(x,y)?.matches("canvas[data-model-viewport]")===true,p);
      if(!hit)continue;
      await a.page.mouse.click(p.x,p.y);
      try{await a.shown(/^Exact body selected\.$/,2200);picked=true;console.log(JSON.stringify({phase:"loft-physical-pick",point:p,pixelClusters:image.clusters}));break;}
      catch(error){console.log(JSON.stringify({phase:"loft-pick-miss",point:p,reason:String(error)}));}
    }
    assert.ok(picked,"Loft save/cold passed; candidate from actual pixels did not produce exact selection, AP242 UI not reached. "+JSON.stringify(image));
    const downloadStep=a.page.waitForEvent("download",{timeout:28000});
    const [,stepFile]=await Promise.all([a.enter("ExportSTEP"),downloadStep]);
    const stepBytes=await fs.readFile(await stepFile.path()),step=stepBytes.toString("utf8");
    assert.match(stepFile.suggestedFilename(),/\.step$/i);
    assert.equal((await a.receive("execute",1,author,"step")).result.reply.output.text,step);
    assert.match(step,/^ISO-10303-21;/);assert.match(step,/END-ISO-10303-21;\s*$/);
    assert.ok(step.includes("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"));
    assert.ok(step.includes("=OPEN_SHELL("));
    assert.ok(step.includes("RATIONAL_B_SPLINE_SURFACE("));
    assert.doesNotMatch(step,/=(?:CLOSED_SHELL|MANIFOLD_SOLID_BREP|FACETED_BREP)\(/);
    const full=await a.tape(),exports=full.filter(e=>e.d==="out"&&e.value.command?.type==="export_step");
    assert.equal(exports.length,1);
    assert.deepEqual(exports[0].value.command,{type:"export_step",entity:"open-loft",schema:"ap242"});
    assert.equal(exports[0].value.expectedRevision,1);
    await fs.writeFile(out+"/open-loft-ap242.step",stepBytes);await dump("author-full",full);
    for(const info of pages){assert.deepEqual(info.errors,[]);assert.deepEqual([...new Set(await Promise.all(info.wasm))],[expected]);}
    console.log(JSON.stringify({phase:"loft-open-surface-ap242",bodyId:"open-loft",schema:"ap242",revision:1,
      sha256:sha(stepBytes),wasmSha:expected,noClosedSolid:true}));
  }catch(error){
    for(const {label,page} of pages)if(!page.isClosed()){
      try{await fs.writeFile(out+"/"+label+"-failure.history.txt",await page.locator(".command-bar__history").innerText({timeout:4000}));}catch(e){console.error(String(e));}
      try{await fs.writeFile(out+"/"+label+"-failure.body.txt",await page.locator("body").innerText({timeout:4000}));}catch(e){console.error(String(e));}
      try{await dump(label+"-failure",await page.evaluate(()=>window.loftTape??[]));}catch(e){console.error(String(e));}
      try{await page.screenshot({path:out+"/"+label+"-failure.png",timeout:7500});}catch(e){console.error(String(e));}
    }
    throw error;
  }finally{await browser.close();}
}
async function run(){
  await fs.mkdir(out,{recursive:true});
  const server=await serve();
  try{await main();}
  finally{await new Promise(resolve=>server.close(resolve));}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
