#!/usr/bin/env node
/* Stock click verification: node p2-exact-line-selection-ui.cjs <dist> <seed.tomo3d.json> <out>
 * EXPECTED_PRODUCT_SHA/TREE pin the workflow checkout, EXPECTED_WASM_SHA256 pins
 * the official new build. The sibling emitted-WASM fixture generator performs
 * Line creation outside the UI; the UI exercised here is Open/Select/Clear/Save. */
const fs=require("node:fs/promises");
const path=require("node:path");
const http=require("node:http");
const assert=require("node:assert/strict");
const {createHash}=require("node:crypto");
const {execFileSync}=require("node:child_process");
const [distArg,seedArg,outArg]=process.argv.slice(2);
assert.ok(distArg&&seedArg&&outArg,"Usage: node p2-exact-line-selection-ui.cjs <dist> <seed.tomo3d.json> <out>");
const dist=path.resolve(distArg),out=path.resolve(outArg),expected=process.env.EXPECTED_WASM_SHA256;
const product={commit:process.env.EXPECTED_PRODUCT_SHA,tree:process.env.EXPECTED_PRODUCT_TREE};
assert.match(product.commit??"",/^[0-9a-f]{40}$/);
assert.match(product.tree??"",/^[0-9a-f]{40}$/);
assert.match(expected??"",/^[0-9a-f]{64}$/);
const sha=data=>createHash("sha256").update(data).digest("hex");
const receipt={...product,wasmSha:expected,fixtureLineSelected:true,lineAuthoredInUi:false};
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
    window.stockLineTape=[];
    window.Worker=class extends Actual {
      constructor(url,opts){
        super(url,opts);
        this.proof=String(url).includes("kernelSessionV2.worker");
        if(this.proof)this.addEventListener("message",event=>{
          if(typeof event.data?.output==="string") window.stockLineTape.push({d:"in",value:JSON.parse(event.data.output)});
        });
      }
      postMessage(message,...rest){
        if(this.proof&&typeof message?.input==="string") window.stockLineTape.push({d:"out",value:JSON.parse(message.input)});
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
  const tape=()=>page.evaluate(()=>window.stockLineTape);
  const receive=async(op,revision,documentId,kind,minIndex=0)=>{
    const value=await page.waitForFunction(({op,revision,documentId,kind,minIndex})=>
      window.stockLineTape.slice(minIndex).find(x=>x.d==="in"&&x.value.ok&&x.value.result?.op===op&&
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

const pixelWitness="import json,sys\nfrom PIL import Image\na=Image.open(sys.argv[1]).convert(\"RGB\"); w,h=a.size\ndef nearline(x,y):\n    r,g,b=a.getpixel((x,y))\n    p=a.getpixel((x,y-3));q=a.getpixel((x,y+3))\n    return r<145 and b-r>=15 and g-r>=5 and b-g>=5 and min(sum(abs(c-d) for c,d in zip((r,g,b),t)) for t in (p,q))>=24\nif len(sys.argv)==2:\n    bands=[]\n    for y in range(int(.32*h),int(.68*h)):\n        left=None\n        for x in range(int(.15*w),int(.85*w)):\n            if nearline(x,y):\n                if left is None:left=x\n            elif left is not None:\n                if x-left>=16:bands.append((x-left,y,left,x-1))\n                left=None\n        if left is not None and int(.85*w)-left>=16:bands.append((int(.85*w)-left,y,left,int(.85*w)-1))\n    assert bands,\"Could not identify an actual continuous dark blue Line on the stock canvas\"\n    n,y,l,r=max(bands,key=lambda v:(v[0],-abs(v[1]-.5*h)))\n    assert n>=25,(n,y,l,r)\n    print(json.dumps({\"size\":[w,h],\"y\":y,\"left\":l,\"right\":r,\"candidates\":[[int(l+(r-l)*t),y] for t in (.52,.28,.76)]}))\nelse:\n    selected=Image.open(sys.argv[2]).convert(\"RGB\");cleared=Image.open(sys.argv[3]).convert(\"RGB\")\n    assert a.size==selected.size==cleared.size\n    p=json.loads(sys.argv[4])\n    def cyan(img):\n        total=0\n        for y in range(max(0,p['y']-3),min(h,p['y']+4)):\n            for x in range(p['left'],p['right']+1):\n                r,g,b=img.getpixel((x,y))\n                if g-r>=35 and b-r>=45 and g>=120 and b>=135:total+=1\n        return total\n    print(json.dumps({\"before\":cyan(a),\"selected\":cyan(selected),\"cleared\":cyan(cleared)}))\n";

function validateProject(project){
  assert.equal(project.app,"TOMO3D");
  assert.equal(project.schemaVersion,"tomo3d.project.kernel-session/2");
  assert.equal(project.kernelRevision,1);
  assert.deepEqual(project.projectMetadata.meshes,[]);
  assert.deepEqual(project.projectMetadata.curves,[]);
  const journal=JSON.parse(project.kernelCheckpoint);
  assert.equal(journal.schema,"tomo.session-replay/1");
  assert.equal(journal.revision,1);
  assert.equal(journal.entries.length,1);
  const command=JSON.parse(journal.entries[0].command);
  assert.deepEqual(command,{type:"line",id:"exact-line-fixture",start:{x:-5,y:0,z:0},end:{x:5,y:0,z:0}});
}
async function main(){
  await fs.mkdir(out,{recursive:true});
  const seed=await fs.readFile(seedArg),original=JSON.parse(seed);
  validateProject(original);
  const proof=JSON.parse(await fs.readFile(seedArg.replace(/\.tomo3d\.json$/,".proof.json"),"utf8"));
  assert.equal(proof.fixtureSha256,sha(seed));
  assert.equal(proof.wasmSha256,expected);
  assert.equal(proof.displayState,"ready");
  assert.equal(proof.entityId,"exact-line-fixture");
  const {server,url}=await serverForStockDist();
  const contexts=[];
  let browser,a;
  const file=name=>path.join(out,name);
  try{
    browser=await playwright().chromium.launch({executablePath:process.env.CHROMIUM_PATH||undefined,
      args:["--no-sandbox","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
    a=await openPage(browser,url,"line",contexts);
    await a.page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
      name:"exact-line-fixture.tomo3d.json",mimeType:"application/json",buffer:seed});
    const staged=await a.receive("stage_open",1),documentId=staged.documentId,read=await a.receive("read",1,documentId);
    await a.shown(/^Opened project .*exact-line-fixture\.tomo3d\.json/);
    assert.equal(read.result.views.length,1);
    assert.equal(read.result.undoDepth,1);
    assert.equal(read.result.views[0].entityId,"exact-line-fixture");
    const line=read.result.views[0].display;
    assert.equal(line.kind,"curve");assert.equal(line.representation,"line");assert.equal(line.status,"ready");
    assert.deepEqual(line.placement.origin,{x:-5,y:0,z:0});
    assert.deepEqual(line.positions,[[0,0,0],[10,0,0]]);
    assert.equal(line.triangleFaceIds,undefined);
    await a.page.locator(".vp-stats").getByText(/^\s*1\s+objects\s*$/).waitFor({timeout:15000});
    await a.submit("Top");await a.paint();
    await a.submit("Grid");await a.paint();
    await a.submit("ZoomExtents");
    await a.page.waitForTimeout(700);await a.paint();
    await a.canvas.screenshot({path:file("01-unselected.png"),timeout:16000});
    const pixel=JSON.parse(execFileSync("python3",["-c",pixelWitness,file("01-unselected.png")],{encoding:"utf8"}));
    const rect=await a.canvas.boundingBox();assert.ok(rect);
    let picked;
    for(const [x,y] of pixel.candidates){
      const p={x:rect.x+(x+.5)*rect.width/pixel.size[0],y:rect.y+(y+.5)*rect.height/pixel.size[1]};
      if(await a.page.evaluate(({x,y})=>document.elementFromPoint(x,y)?.matches("canvas[data-model-viewport]")===true,p)){picked=p;break;}
    }
    assert.ok(picked,"Actual rendered line is covered by UI chrome");
    const before=(await a.tape()).length;
    await a.page.mouse.click(picked.x,picked.y);
    await a.shown(/^Exact curve selected\.$/);await a.paint();
    await a.canvas.screenshot({path:file("02-exact-curve-selected.png"),timeout:16000});
    assert.equal(await a.page.locator(".command-bar__history .command-bar__log-text").filter({hasText:/^Exact (?:body|face|edge) selected\.$/}).count(),0);
    await a.submit("SelNone");await a.paint();
    await a.canvas.screenshot({path:file("03-selection-cleared.png"),timeout:16000});
    const colors=JSON.parse(execFileSync("python3",["-c",pixelWitness,file("01-unselected.png"),
      file("02-exact-curve-selected.png"),file("03-selection-cleared.png"),JSON.stringify(pixel)],{encoding:"utf8"}));
    assert.ok(colors.selected-colors.before>=14,"Selected curve did not acquire the actual cyan canvas tint: "+JSON.stringify(colors));
    assert.ok(colors.selected-colors.cleared>=14&&Math.abs(colors.cleared-colors.before)<=3,"SelNone did not restore the resting Line tint: "+JSON.stringify(colors));
    assert.deepEqual((await a.tape()).slice(before).filter(e=>e.d==="out"),[],"Selection or clearing changed the Rust document");
    const checkpointBegin=(await a.tape()).length;
    const pending=a.page.waitForEvent("download",{timeout:30000});
    const [,download]=await Promise.all([a.submit("Save"),pending]);
    const bytes=await fs.readFile(await download.path()),saved=JSON.parse(bytes);
    validateProject(saved);
    assert.equal(saved.kernelCheckpoint,original.kernelCheckpoint,"Selection must not alter the exact Line history");
    assert.equal((await a.receive("checkpoint",1,documentId,undefined,checkpointBegin)).result.archive,saved.kernelCheckpoint);
    await fs.writeFile(file("exact-line-selection-saved.tomo3d.json"),bytes);
    await dump("line-click-worker",await a.tape());
    for(const {errors,wasmHashes} of contexts){
      assert.deepEqual(errors,[]);
      assert.deepEqual([...new Set(await Promise.all(wasmHashes))],[expected]);
    }
    Object.assign(receipt,{entityId:"exact-line-fixture",fixtureSha:sha(seed),documentId,revision:1,validClick:picked,
      visiblePixels:colors,checkpointSha:sha(saved.kernelCheckpoint),selectedAndCleared:true,checkpointByteIdentical:true});
    await fs.writeFile(file("result.json"),JSON.stringify(receipt,null,2)+"\n");
    check("stock-exact-line-picked-highlighted-and-cleared",receipt);
  }catch(err){
    if(a&&!a.page.isClosed()){
      try{await dump("line-failure",await a.tape());}catch(e){console.error(String(e));}
      try{await fs.writeFile(file("line-failure.body.txt"),await a.page.locator("body").innerText({timeout:4000}));}catch(e){console.error(String(e));}
      try{await a.page.screenshot({path:file("line-failure.png"),timeout:7500});}catch(e){console.error(String(e));}
    }
    throw err;
  }finally{
    try{await browser?.close();}
    finally{await new Promise(resolve=>server.close(resolve));}
  }
}
main().catch(error=>{console.error(error);process.exitCode=1;});
