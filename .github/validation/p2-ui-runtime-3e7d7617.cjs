const assert=require("node:assert/strict");
const {createHash}=require("node:crypto");
const {createServer}=require("node:http");
const fs=require("node:fs/promises");
const path=require("node:path");
const {chromium}=require(process.env.P2_PLAYWRIGHT_MODULE||"playwright");
const [dist,out]=process.argv.slice(2).map(item=>path.resolve(item));
const sha=bytes=>createHash("sha256").update(bytes).digest("hex");
const mime={".html":"text/html",".js":"text/javascript",".css":"text/css",".wasm":"application/wasm",
  ".json":"application/json",".svg":"image/svg+xml"};

async function main(){
  await fs.mkdir(out,{recursive:true});
  const assets=(await fs.readdir(path.join(dist,"assets"))).filter(name=>/^prism_bg-.*\.wasm$/.test(name));
  assert.equal(assets.length,1,"stock bundle includes one Rust WASM asset");
  const wasmSha=sha(await fs.readFile(path.join(dist,"assets",assets[0])));
  const server=createServer(async(req,res)=>{
    const pathname=decodeURIComponent(new URL(req.url,"http://localhost").pathname);
    const file=path.resolve(dist,"."+(pathname==="/"?"/index.html":pathname));
    if(!file.startsWith(dist+path.sep)){res.writeHead(403).end();return;}
    try{const bytes=await fs.readFile(file);res.writeHead(200,{"Content-Type":mime[path.extname(file)]||"application/octet-stream",
      "Cache-Control":"no-store"}).end(bytes);}
    catch{res.writeHead(404).end();}
  });
  await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
  const origin="http://127.0.0.1:"+server.address().port;
  let browser;
  const contexts=[];
  function dump(label,tape){return fs.writeFile(path.join(out,label+".ndjson"),tape.map(v=>JSON.stringify(v)).join("\n")+"\n");}
  async function start(label){
    const context=await browser.newContext({viewport:{width:1400,height:1100},locale:"en-US",
      serviceWorkers:"block",acceptDownloads:true,storageState:{cookies:[],origins:[]}});
    const page=await context.newPage(),errors=[],wasm=[];
    const record={label,context,page,errors,wasm};
    contexts.push(record);
    page.on("pageerror",e=>errors.push(String(e)));
    page.on("response",r=>{
      if(new URL(r.url()).pathname.endsWith(".wasm")) wasm.push(r.body().then(sha).catch(e=>String(e)));
    });
    await page.route("**/*",r=>r.request().url().startsWith(origin+"/")?r.continue():r.abort());
    await page.addInitScript(()=>{
      const NativeWorker=window.Worker;window.p2Tape=[];
      // Passive wrapper, no writeable app refs, no synthetic geometry or Worker responses.
      window.Worker=class extends NativeWorker{
        constructor(url,options){
          super(url,options);
          this.route=String(url).includes("kernelSessionV2.worker")?"v2":
            String(url).includes("kernelSession.worker")?"v1":undefined;
          if(this.route)this.addEventListener("message",e=>{
            if(typeof e.data?.output==="string")window.p2Tape.push({d:"in",route:this.route,value:JSON.parse(e.data.output)});
          });
        }
        postMessage(message,...rest){
          if(this.route&&typeof message?.input==="string")window.p2Tape.push({d:"out",route:this.route,value:JSON.parse(message.input)});
          return super.postMessage(message,...rest);
        }
      };
    });
    await page.goto(origin,{waitUntil:"domcontentloaded"});
    const canvas=page.locator("canvas[data-model-viewport]");
    const input=page.getByRole("textbox",{name:"Rhino command input"});
    await canvas.waitFor({timeout:30000});await input.waitFor();
    const enter=async cmd=>{await input.fill(cmd);await input.press("Enter");};
    const tape=()=>page.evaluate(()=>window.p2Tape);
    const history=page.locator(".command-bar__history .command-bar__log-text");
    const presented=async message=>{
      await history.filter({hasText:message}).last().waitFor({state:"visible",timeout:35000});
    };
    const nextPaint=()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    const receive=async(op,revision,doc)=>{
      const handle=await page.waitForFunction(({op,revision,doc})=>window.p2Tape.find(e=>e.d==="in"&&
        e.route==="v2"&&e.value.ok&&e.value.result?.op===op&&e.value.revision===revision&&
        (!doc||e.value.documentId===doc))?.value,{op,revision,doc},{timeout:35000});
      return handle.jsonValue();
    };
    return {...record,canvas,enter,tape,receive,presented,nextPaint};
  }
  try{
    browser=await chromium.launch({executablePath:process.env.P2_CHROMIUM||undefined,
      args:["--no-sandbox","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
    const a=await start("author");
    const wants=[["Box Width=12m Depth=12m Height=12m","box"],["Cylinder Radius=0.5m Height=1m","cylinder"],
      ["Sphere Radius=0.25m","sphere"],["Cone Radius=0.5m Height=1.5m","cone"]];
    let authorId,boxId,authored;
    for(const [index,[typed,type]] of wants.entries()){
      await a.enter(typed);
      const reply=await a.receive("read",index+1,authorId);
      authorId??=reply.documentId;
      const writes=(await a.tape()).filter(e=>e.d==="out"&&e.route==="v2"&&e.value.op==="execute"&&e.value.expectedRevision===index);
      assert.equal(writes.length,1);
      const {command,documentId}=writes[0].value;
      assert.equal(documentId,authorId);assert.equal(command.type,type);
      if(index===0)boxId=command.id;
      authored=reply.result.views;
      assert.equal(authored.length,index+1);
      const created=authored.find(v=>v.entityId===command.id)?.display;
      assert.equal(created?.kind,"body");assert.equal(created.status,"ready");
      assert.ok(created.triangleFaceIds.length);
      const name=type[0].toUpperCase()+type.slice(1);
      await a.presented(new RegExp("^Created exact "+name+"\\.$"));
      console.log(JSON.stringify({phase:"authored",type,documentId,revision:index+1,bodyId:command.id,appPublished:true}));
    }
    const download=a.page.waitForEvent("download",{timeout:23000});
    const refusal=a.page.waitForFunction(()=>Array.from(document.querySelectorAll(".command-bar__history .command-bar__log-text"))
      .map(node=>node.textContent?.trim()).find(text=>/^Save:\s/.test(text??"")) || null,undefined,{timeout:26000})
      .then(handle=>handle.jsonValue()).then(message=>{throw Error("Product rejected Save: "+message);});
    let savedDownload;
    try{
      [,savedDownload]=await Promise.all([a.enter("Save"),Promise.race([download,refusal])]);
    }catch(error){
      const tape=await a.tape();
      const checkpoint=tape.filter(e=>e.route==="v2"&&e.value.op==="checkpoint");
      const latestHistory=await a.page.locator(".command-bar__history").innerText({timeout:4000})
        .catch(readError=>"(unable to read visible command history: "+String(readError)+")");
      const diagnostic={phase:"save-failure",documentId:authorId,reason:String(error),
        checkpointPosted:checkpoint.some(e=>e.d==="out"),latestHistory};
      await fs.writeFile(path.join(out,"save-failure.json"),JSON.stringify(diagnostic,null,2)+"\n");
      console.error(JSON.stringify(diagnostic));
      throw error;
    }
    const bytes=await fs.readFile(await savedDownload.path());
    await fs.writeFile(path.join(out,"exact-v2.tomo3d.json"),bytes);
    const saved=JSON.parse(bytes);
    assert.equal(saved.schemaVersion,"tomo3d.project.kernel-session/2");
    assert.equal(saved.kernelRevision,4);assert.equal(typeof saved.kernelCheckpoint,"string");
    assert.deepEqual(saved.projectMetadata.meshes,[]);assert.deepEqual(saved.projectMetadata.curves,[]);
    assert.equal((await a.receive("checkpoint",4,authorId)).result.archive,saved.kernelCheckpoint);
    const authorTape=await a.tape();await dump("author",authorTape);
    await a.canvas.screenshot({path:path.join(out,"author.png"),timeout:12000});
    assert.deepEqual([...new Set(await Promise.all(a.wasm))],[wasmSha]);
    await a.context.close();
    console.log(JSON.stringify({phase:"saved",documentId:authorId,revision:4,sha256:sha(bytes)}));

    const b=await start("cold");
    await b.page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
      name:"exact-v2.tomo3d.json",mimeType:"application/json",buffer:bytes});
    const stage=await b.receive("stage_open",4),adopted=stage.documentId;
    assert.notEqual(adopted,authorId,"cold Open stages a fresh incarnation");
    const request=(await b.tape()).find(e=>e.d==="out"&&e.route==="v2"&&e.value.op==="stage_open");
    assert.equal(request.value.archive,saved.kernelCheckpoint);
    const cold=(await b.receive("read",4,adopted)).result.views;
    assert.deepEqual(cold,authored);
    await b.presented(/^Opened project .*exact-v2\.tomo3d\.json/);
    await b.nextPaint();
    await b.canvas.screenshot({path:path.join(out,"cold.png"),timeout:12000});
    console.log(JSON.stringify({phase:"reopened",authorId,documentId:adopted,revision:4,bodyCount:4}));

    // Previous witnessed screenshot at this fixed viewport put the Box apex at the
    // canvas midpoint. Click the interior of its visible top face, away from axes.
    const pickBox=async()=>{
      const rect=await b.canvas.boundingBox();
      assert.ok(rect);
      const click={x:rect.x+rect.width*.527,y:rect.y+rect.height*.558};
      console.log(JSON.stringify({phase:"actual-viewport-click",rect,click}));
      await b.page.mouse.click(click.x,click.y);
      await b.presented(/^Exact body selected\.$/);
    };
    await pickBox();
    await b.enter("Move Delta=0.25,0,0");
    const moved=(await b.receive("read",5,adopted)).result.views;
    await b.presented(/^Exact Move: published\.$/);
    const find=(views,id)=>views.find(v=>v.entityId===id).display;
    const before=find(cold,boxId),after=find(moved,boxId);
    assert.equal(after.placement.origin.x,before.placement.origin.x+.25);
    assert.deepEqual({...after,placement:before.placement},before);
    for(const item of cold.filter(e=>e.entityId!==boxId))assert.deepEqual(find(moved,item.entityId),item.display);
    await b.enter("Undo");assert.deepEqual((await b.receive("read",6,adopted)).result.views,cold);
    await b.nextPaint();
    await b.enter("Redo");assert.deepEqual((await b.receive("read",7,adopted)).result.views,moved);
    const tape=await b.tape();await dump("cold",tape);
    const writes=tape.filter(e=>e.d==="out"&&e.route==="v2"&&e.value.op==="execute").map(e=>e.value);
    assert.deepEqual(writes.map(o=>[o.documentId,o.expectedRevision,o.command.type]),
      [[adopted,4,"move"],[adopted,5,"undo"],[adopted,6,"redo"]]);
    assert.equal(writes[0].command.body,boxId);
    assert.deepEqual([...authorTape,...tape].filter(e=>e.d==="out"&&e.route==="v1"&&
      ["apply","undo","redo"].includes(e.value.op)),[]);
    assert.deepEqual([...new Set(await Promise.all(b.wasm))],[wasmSha]);
    assert.deepEqual(contexts.flatMap(c=>c.errors),[]);
    console.log(JSON.stringify({phase:"baseline-complete",documentId:adopted,bodyId:boxId,revisions:[4,5,6,7],actualPick:true,wasmSha}));

    // Independent exact STEP witness. Use the actual typed command and a fresh file chooser,
    // not the browser's old native STEP toolbar route or a synthetic Worker request.
    await b.nextPaint();
    await pickBox();
    const exportDownload=b.page.waitForEvent("download",{timeout:28000});
    const [,stepFile]=await Promise.all([b.enter("ExportSTEP"),exportDownload]);
    assert.match(stepFile.suggestedFilename(),/\.step$/i);
    const stepBytes=await fs.readFile(await stepFile.path());
    const stepText=stepBytes.toString("utf8");
    assert.match(stepText,/^ISO-10303-21;/);
    assert.match(stepText,/END-ISO-10303-21;\s*$/);
    const withStep=await b.tape();
    const exportRequest=withStep.filter(e=>e.d==="out"&&e.route==="v2"&&e.value.command?.type==="export_step");
    assert.equal(exportRequest.length,1);
    assert.deepEqual(exportRequest[0].value.command,{type:"export_step",entity:boxId,schema:"ap242"});
    assert.equal(exportRequest[0].value.documentId,adopted);assert.equal(exportRequest[0].value.expectedRevision,7);
    const exportReply=withStep.find(e=>e.d==="in"&&e.route==="v2"&&e.value.documentId===adopted&&
      e.value.result?.reply?.output?.kind==="step")?.value;
    assert.equal(exportReply?.revision,7,"STEP export does not write or consume Undo");
    assert.equal(exportReply.result.reply.output.text,stepText,"download bytes are Rust's STEP reply");
    await fs.writeFile(path.join(out,"exact-roundtrip.step"),stepBytes);
    await dump("step-export",withStep);
    console.log(JSON.stringify({phase:"step-exported",schema:"ap242",documentId:adopted,bodyId:boxId,
      revision:7,sha256:sha(stepBytes)}));

    const c=await start("step-import");
    const chooser=c.page.waitForEvent("filechooser",{timeout:18000});
    const [,stepChooser]=await Promise.all([c.enter("Import"),chooser]);
    await stepChooser.setFiles({name:"exact-roundtrip.step",mimeType:"application/step",buffer:stepBytes});
    const imported=await c.receive("read",1);
    await c.presented(/^Exact STEP import: published\.$/);
    assert.notEqual(imported.documentId,adopted);
    assert.equal(imported.result.views.length,1);
    const importedDisplay=imported.result.views[0].display;
    assert.equal(importedDisplay.kind,"body");assert.equal(importedDisplay.status,"ready");
    assert.equal(new Set(importedDisplay.triangleFaceIds).size,6,"closed Box keeps all six owned faces");
    const worldBounds=display=>{
      const {origin,x_axis,y_axis,normal}=display.placement;
      const mins=[Infinity,Infinity,Infinity],maxes=[-Infinity,-Infinity,-Infinity];
      for(const [x,y,z] of display.positions)for(const [index,key] of ["x","y","z"].entries()){
        const world=origin[key]+x*x_axis[key]+y*y_axis[key]+z*normal[key];
        mins[index]=Math.min(mins[index],world);maxes[index]=Math.max(maxes[index],world);
      }
      return [...mins,...maxes];
    };
    const sourceBounds=worldBounds(after),roundtripBounds=worldBounds(importedDisplay);
    assert.ok(sourceBounds.every((value,i)=>Math.abs(value-roundtripBounds[i])<1e-7),
      "STEP roundtrip changed Box world bounds: "+JSON.stringify({sourceBounds,roundtripBounds}));
    const importedTape=await c.tape();
    const importRequest=importedTape.filter(e=>e.d==="out"&&e.route==="v2"&&e.value.command?.type==="import_step");
    assert.equal(importRequest.length,1);
    assert.equal(importRequest[0].value.documentId,imported.documentId);
    assert.equal(importRequest[0].value.expectedRevision,0);
    assert.equal(importRequest[0].value.command.text,stepText,"actual picker transmitted the downloaded bytes");
    assert.deepEqual(importedTape.filter(e=>e.d==="out"&&e.route==="v1"&&e.value.op==="apply"),[]);
    assert.deepEqual([...new Set(await Promise.all(c.wasm))],[wasmSha]);
    assert.deepEqual(contexts.flatMap(o=>o.errors),[]);
    await c.canvas.screenshot({path:path.join(out,"step-import.png"),timeout:12000});
    await dump("step-import",importedTape);
    console.log(JSON.stringify({phase:"step-roundtrip-complete",documentId:imported.documentId,revision:1,
      bodyId:imported.result.views[0].entityId,ownedFaces:6,sourceBounds,roundtripBounds,wasmSha}));
  }catch(error){
    for(const {label,page,errors} of contexts){
      if(page.isClosed())continue;
      try{
        const history=await page.locator(".command-bar__history").innerText({timeout:4000});
        await fs.writeFile(path.join(out,label+"-failure.history.txt"),history+"\n");
      }catch{}
      try{
        await dump(label+"-failure",await page.evaluate(()=>window.p2Tape));
        const text=(await page.locator("body").innerText({timeout:4000})).split("\n").slice(-90).join("\n");
        await fs.writeFile(path.join(out,label+"-failure.txt"),[...errors,text].join("\n"));
        await page.screenshot({path:path.join(out,label+"-failure.png"),timeout:5000});
      }catch{}
    }
    throw error;
  }finally{await browser?.close();await new Promise(resolve=>server.close(resolve));}
}
main().catch(e=>{console.error(e);process.exitCode=1;});
