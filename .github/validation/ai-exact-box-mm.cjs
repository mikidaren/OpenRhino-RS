// Run only against the composed, pinned, stock build; this never starts/builds the product.
// TOMO_BASE_URL=http://127.0.0.1:4173/ TOMO_PROOF_COMMIT=<full sha> node ai-exact-box-mm.cjs
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const {createHash} = require("node:crypto");
const {chromium} = require(process.env.PLAYWRIGHT_MODULE || "playwright");

const base = new URL(process.env.TOMO_BASE_URL || "http://127.0.0.1:4173/");
const commit = process.env.TOMO_PROOF_COMMIT;
assert(/^[a-f0-9]{40}$/.test(commit || ""), "Set TOMO_PROOF_COMMIT to the served artifact's verified full commit SHA.");
const out = path.resolve(process.env.TOMO_PROOF_OUT || "ai-exact-box-mm-proof");
const prompt = "创建一个长方体 1米×750毫米×35厘米";
const expected = [1,.75,.35];
const plannedCommand = "Box Width=1m Depth=0.75m Height=0.35m";
const blankName = "TOMO-AI-MM-Blank";
const wait = 30_000;

async function main() {
  await fs.mkdir(out,{recursive:true});
  const browser = await chromium.launch({headless:true,args:["--no-sandbox","--use-gl=angle","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    const context = await browser.newContext({locale:"en-US",viewport:{width:1440,height:1000},acceptDownloads:true,serviceWorkers:"block"});
    const attemptedExternal=[], dialogs=[], wasmEvidence=[];
    await context.route("**/*",async route=>{
      const request=route.request(), url=new URL(request.url());
      if (/^https?:$/.test(url.protocol) && (url.origin!==base.origin || !["GET","HEAD"].includes(request.method()))) {
        attemptedExternal.push({origin:url.origin,method:request.method()});
        await route.abort();
      } else await route.continue();
    });
    context.on("response",response=>{
      if(!/\/prism_bg-[^/]+\.wasm(?:\?.*)?$/.test(response.url()) || !response.ok())return;
      wasmEvidence.push(response.body().then(body=>({asset:new URL(response.url()).pathname,
        sha256:createHash("sha256").update(body).digest("hex")})));
    });
    // Transparent browser-boundary witness. No response spoofing or app state injection.
    await context.addInitScript(()=>{
      const BrowserWorker=window.Worker;
      const events=[];
      Object.defineProperty(window,"__tomoAiBoxProof",{value:events});
      window.Worker=new Proxy(BrowserWorker,{construct(target,args,newTarget){
        const worker=Reflect.construct(target,args,newTarget);
        const uri=new URL(String(args[0]),location.href);
        if(!/\/kernelSessionV2\.worker-[^/]+\.js$/.test(uri.pathname))return worker;
        const send=worker.postMessage.bind(worker);
        worker.postMessage=(data,...rest)=>{
          if(typeof data?.input==="string")events.push({direction:"request",worker:uri.pathname,id:data.id,body:JSON.parse(data.input)});
          return send(data,...rest);
        };
        worker.addEventListener("message",({data})=>{
          const body=typeof data?.output==="string"?JSON.parse(data.output):null;
          events.push({direction:"reply",worker:uri.pathname,id:data?.id,body,transportError:data?.transportError});
        });
        return worker;
      }});
    });
    const page=await context.newPage();
    page.on("dialog",async d=>{dialogs.push({type:d.type(),message:d.message()});await d.dismiss();});
    await page.goto(base.href,{waitUntil:"domcontentloaded"});
    const command=page.getByRole("textbox",{name:"Rhino command input",exact:true});
    await command.waitFor({timeout:wait});
    const issue=async text=>{await command.fill(text);await command.press("Enter");};
    const trace=()=>page.evaluate(()=>window.__tomoAiBoxProof);
    const writes=events=>events.filter(x=>x.direction==="request"&&x.body.op==="execute");
    const waitRead=async (revision,bodyCount)=>{
      await page.waitForFunction(({revision,bodyCount})=>window.__tomoAiBoxProof.some(e=>
        e.direction==="reply"&&e.body?.ok&&e.body?.revision===revision&&e.body?.result?.op==="read"&&
        e.body.result.views?.length===bodyCount),{revision,bodyCount},{timeout:wait});
      return (await trace()).find(e=>e.direction==="reply"&&e.body?.ok&&e.body.revision===revision&&
        e.body.result?.op==="read"&&e.body.result.views.length===bodyCount);
    };
    const save=async filename=>{
      const waiting=page.waitForEvent("download",{timeout:wait});
      await issue("SaveAs File="+filename);
      const download=await waiting;
      const archive=path.join(out,filename+".tomo3d.json");
      await download.saveAs(archive);
      return JSON.parse(await fs.readFile(archive,"utf8"));
    };

    // Open, rather than edit Options on the active scene: setting model units
    // by an undoable scene edit would disqualify an otherwise fresh exact owner.
    const open=page.waitForEvent("filechooser",{timeout:wait});
    await issue("Open");
    await (await open).setFiles({
      name:"ai-mm-empty.tomo3d.json",mimeType:"application/json",
      buffer:Buffer.from(JSON.stringify({app:"TOMO3D",schemaVersion:2,name:blankName,
        meshes:[],curves:[],options:{units:"mm",appearance:{language:"en"}}})),
    });
    await page.getByText(new RegExp("Opened project.*"+blankName)).first().waitFor({timeout:wait});
    const before=await save("ai-mm-before");
    assert.equal(before.options?.units,"mm","The file picker must produce a real mm document.");
    assert.deepEqual(before.meshes,[]);
    assert.deepEqual(before.curves,[]);
    assert.equal(writes(await trace()).length,0);

    await issue("TomoAI");
    const panel=page.getByRole("dialog",{name:"TOMO AI · Design Copilot",exact:true});
    await panel.getByLabel("Natural-language plan prompt",{exact:true}).fill(prompt);
    await panel.getByRole("button",{name:"Generate Plan",exact:true}).click();
    const script=panel.getByLabel("Command script (editable)",{exact:true});
    await script.waitFor({timeout:wait});
    const run=panel.getByRole("button",{name:"Run",exact:true});
    await page.waitForFunction(({expected})=>[...document.querySelectorAll('[role=dialog] textarea')]
      .some(e=>e.value===expected && e.readOnly),{expected:plannedCommand},{timeout:wait});
    assert.equal((await script.inputValue()).trim(),plannedCommand);
    assert.equal(await script.evaluate(e=>e.readOnly),true);
    assert.equal(writes(await trace()).length,0,"Generate Plan must not write.");
    assert.match((await page.locator(".vp-stats > span").first().innerText()).trim(),/^0\s+objects$/);
    assert.deepEqual(attemptedExternal,[]);
    assert.deepEqual(dialogs,[]);

    // This explicit Run is the only approval, not Generate Plan.
    await run.click();
    await panel.getByText("Exact Box created. Undo is available.",{exact:true}).waitFor({timeout:wait});
    const done=await waitRead(1,1), events=await trace(), dispatched=writes(events);
    assert.equal(dispatched.length,1,"Run must issue exactly one Rust mutation.");
    const req=dispatched[0], box=req.body.command;
    assert.equal(req.body.expectedRevision,0);
    assert.equal(box.type,"box");
    assert.deepEqual([box.width,box.depth,box.height],expected);
    const ack=events.filter(e=>e.direction==="reply"&&e.worker===req.worker&&e.id===req.id&&
      e.body?.documentId===req.body.documentId&&e.body?.result?.op==="execute");
    assert.equal(ack.length,1);
    assert.equal(ack[0].body.ok,true);
    assert.equal(ack[0].body.revision,1);
    assert.equal(ack[0].body.result.reply.output.kind,"edited");
    assert.deepEqual(ack[0].body.result.reply.output.change.upserted,[box.id]);
    const view=done.body.result.views[0];
    assert.equal(view.entityId,box.id);
    assert.equal(view.display.kind,"body");
    assert.equal(view.display.status,"ready");
    // The command/archived analytic body is f64, but the shipped display
    // positions are f32. Bound a span by the error of its two endpoints.
    const displayed=expected.map((dimension,axis)=>{
      const points=view.display.positions.map(p=>p[axis]),min=Math.min(...points),max=Math.max(...points);
      assert(Number.isFinite(min)&&Number.isFinite(max)&&max>min,"Invalid displayed Box bounds on axis "+axis);
      const tolerance=(Math.abs(min)+Math.abs(max))*2**-24;
      return {axis,span:max-min,dimension,tolerance};
    });
    const spans=displayed.map(({span})=>span);
    console.log(JSON.stringify({phase:"committed-box-projection",authoritativeDimensionsMetres:[box.width,box.depth,box.height],displayed}));
    await fs.writeFile(path.join(out,"worker-box.ndjson"),events.map(e=>JSON.stringify(e)).join("\n")+"\n");
    await fs.writeFile(path.join(out,"box-projection.json"),JSON.stringify(displayed,null,2)+"\n");
    for(const {axis,span,dimension,tolerance} of displayed)
      assert(Math.abs(span-dimension)<=tolerance,"Display axis "+axis+": "+span+" vs "+dimension+"; f32 endpoint bound "+tolerance);
    assert.equal(done.body.result.undoDepth,1);
    assert.equal(done.body.result.redoDepth,0);
    assert.equal(await run.isEnabled(),false,"The approved plan must be single-use.");
    await page.screenshot({path:path.join(out,"ai-box-done.png")});

    const saved=await save("ai-mm-after");
    assert.equal(saved.schemaVersion,"tomo3d.project.kernel-session/2");
    assert.equal(saved.kernelRevision,1);
    assert.equal(saved.projectMetadata.options.units,"mm");
    assert.deepEqual(saved.projectMetadata.meshes,[]);
    assert.deepEqual(saved.projectMetadata.curves,[]);
    const journal=JSON.parse(saved.kernelCheckpoint);
    assert.equal(journal.schema,"tomo.session-replay/1");
    assert.equal(journal.revision,1);
    assert.equal(journal.entries.length,1);
    assert.deepEqual(JSON.parse(journal.entries[0].command),box);

    const undo=panel.getByRole("button",{name:/^(?:Undo|撤销 Undo)$/});
    assert.equal(await undo.count(),1,"Use the one actual Undo button in the AI panel.");
    assert.equal(await undo.isEnabled(),true,"AI panel Undo is unavailable.");
    await undo.click();
    const undone=await waitRead(2,0);
    assert.equal(undone.body.documentId,req.body.documentId,"Undo must target the same exact document.");
    assert.equal(undone.body.result.undoDepth,0);
    assert.equal(undone.body.result.redoDepth,1);
    assert.deepEqual(writes(await trace()).map(e=>e.body.command.type),["box","undo"]);
    assert.deepEqual(attemptedExternal,[]);
    assert.deepEqual(dialogs,[]);
    const runtime=await Promise.all(wasmEvidence);
    assert(runtime.length>0,"No real compiled Rust WASM response was observed.");
    if(process.env.TOMO_EXPECTED_WASM_SHA)
      assert(runtime.some(a=>a.sha256===process.env.TOMO_EXPECTED_WASM_SHA),"The expected stock WASM binary was not loaded.");
    await fs.writeFile(path.join(out,"worker.ndjson"),(await trace()).map(e=>JSON.stringify(e)).join("\n")+"\n");
    const proof={commit,base:base.href,prompt,unit:"mm",bodyId:box.id,dimensionsMetres:[box.width,box.depth,box.height],displaySpansMetres:spans,
      actualRustRevisions:[0,1,2],mutatingCommands:["box","undo"],meshes:0,externalRequests:0,
      explicitRun:true,savedExactCheckpoint:true,runtime};
    await fs.writeFile(path.join(out,"result.json"),JSON.stringify(proof,null,2)+"\n");
    console.log(JSON.stringify(proof));
  } finally {await browser.close();}
}
main().catch(error=>{console.error(error);process.exitCode=1;});
