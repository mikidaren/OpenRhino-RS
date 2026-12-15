// Exact live mixed CAD review test; serve the isolated host tree with
// VITE_TOMO_MIXED_CONTOUR_PREVIEW=1 on loopback (Vite dev is sufficient).
// This uses only generated public/synthetic records; --fixture-check has no browser.
const assert=require("node:assert/strict");

const z=500;
const line=(layer,x,y,u,v)=>[0,"LINE",8,layer,10,x,20,y,30,z,11,u,21,v,31,z];
const arc=(layer,x,y,r,a,b)=>[0,"ARC",8,layer,10,x,20,y,30,z,40,r,50,a,51,b];
const textMarker="SYNTHETIC TEXT MUST NOT BECOME A COMMAND";
const sent="synthetic-mixed-contour.dxf";
function drawing(span=6000) {
  const names=["WITNESS","PROFILE","NOTES"];
  return Buffer.from([0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1027",9,"$INSUNITS",70,0,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,names.length,
    ...names.flatMap(n=>[0,"LAYER",2,n,70,0,62,7,6,"CONTINUOUS"]),0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",
    ...line("WITNESS",2000,-3000,8000,-3000),
    ...line("PROFILE",0,0,span,0),...arc("PROFILE",span,2000,2000,270,90),
    ...line("PROFILE",span,4000,0,4000),...line("PROFILE",0,4000,0,0),
    ...arc("PROFILE",2000,2000,500,0,180),...arc("PROFILE",2000,2000,500,180,360),
    0,"TEXT",8,"NOTES",10,1000,20,2000,30,z,40,250,1,textMarker,
    0,"ENDSEC",0,"EOF",""].join("\n"));
}
if(require.main!==module){
  module.exports={drawing,textMarker};
  return;
}
if(process.argv[2]==="--fixture-check"){
  const src=drawing().toString("utf8"),swap=drawing(6500).toString("utf8");
  for(const data of [src,swap]){
    assert.equal(data.match(/\n0\nLINE\n/g)?.length,4);
    assert.equal(data.match(/\n0\nARC\n/g)?.length,3);
    assert.equal(data.match(/\n0\nTEXT\n/g)?.length,1);
    assert.match(data,/\$INSUNITS\n70\n0/);
    assert.match(data,/\nENDSEC\n0\nEOF\n$/);
  }
  assert.notEqual(src,swap,"same name must receive different bytes");
  console.log("PASS synthetic fixture inventory; no browser opened");
  process.exit(0);
}

const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
const mode=process.argv[3]??"--full";
assert(["--full","--adoption-only"].includes(mode));
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&
  !url.username&&!url.password&&!url.search&&!url.hash,"Use a loopback server without credentials.");

// Hold real Worker replies in the browser transport after computation but
// before App delivery. No fabricated geometry, metadata, receipts, or reports.
function installUnmodifiedLateReplyHarness(){
  const source=window.Worker;
  const held=[];
  let next=false,delivering=false,overlays=0;
  const released=new Set();
  const label="Calibrated contours, read-only";
  new MutationObserver(records=>{
    for(const record of records) for(const node of record.addedNodes) if(node instanceof Element&&
      (node.getAttribute("aria-label")===label||node.querySelector(`[aria-label="${label}"]`))) overlays++;
  }).observe(document,{subtree:true,childList:true});
  window.Worker=class extends source {
    constructor(...args){
      super(...args);
      this.addEventListener("message",event=>{
        if(!delivering&&next&&event.data?.op==="contours"&&event.data.ok===true){
          event.stopImmediatePropagation();
          next=false;
          held.push({target:this,packet:event.data});
        }
      });
    }
  };
  window.__lateContourBrowserProof={
    arm:()=>{next=true;},
    count:()=>held.length,
    overlays:()=>overlays,
    released:()=>released.size,
    release:()=>{
      const old=held.shift();
      if(!old)return false;
      const key=[old.packet.documentLease,old.packet.draftRevision,old.packet.requestId].join("/");
      if(released.has(key))return false;
      released.add(key);
      delivering=true;
      try{old.target.dispatchEvent(new MessageEvent("message",{data:old.packet}));}
      finally{delivering=false;}
      return true;
    },
  };
}

async function main(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1130,height:930},deviceScaleFactor:1,
      locale:"en-US",serviceWorkers:"block"});
    const outbound=[],errors=[],dialogs=[];
    const localURL=address=>{
      const target=new URL(address);
      return target.host===url.host&&["http:","ws:"].includes(target.protocol);
    };
    await context.route("**/*",route=>{
      if(localURL(route.request().url())) return route.continue();
      outbound.push(new URL(route.request().url()).origin);
      return route.abort();
    });
    await context.routeWebSocket("**/*",socket=>{
      if(localURL(socket.url())) socket.connectToServer();
      else {outbound.push(new URL(socket.url()).origin);void socket.close();}
    });
    await context.addInitScript(installUnmodifiedLateReplyHarness);
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||60000));
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",dialog=>{dialogs.push(dialog.type());void dialog.dismiss();});
    await page.goto(url.href,{waitUntil:"domcontentloaded"});

    const input=page.locator(".command-bar__input"),log=page.locator(".command-bar__log-text");
    const modal=page.getByRole("dialog",{name:"Import CAD Layers"});
    const btn=(name)=>modal.getByRole("button",{name,exact:true});
    const final=btn("Import CAD"),calibrate=btn("Calibrate mixed DXF with a known length (two points)");
    const read=btn("Read closed contours (read-only)"),close=btn("Close contour preview");
    const ref=modal.getByRole("textbox",{name:"Evidence reference"});
    const review=modal.getByRole("group",{name:"Mixed calibration review",exact:true});
    const region=page.getByRole("region",{name:"Calibrated contours, read-only"});
    const select=region.getByRole("combobox",{name:"Contour to read"});
    const image=region.getByRole("img",{name:"Read-only Top contour preview"});
    const openInput=page.getByLabel("Import CAD .dxf or .dwg file",{exact:true});
    const saveBtn=page.getByRole("button",{name:"Save",exact:true}).first();
    const ai=page.getByRole("dialog",{name:"TOMO AI · Design Copilot"});

    async function cmd(command){await input.fill(command);await input.press("Enter");}
    async function save(){
      // When the modal blocks its background, invoke the very same real
      // toolbar Save click. This bypasses pointer layering only, not IO.
      const present=await modal.isVisible();
      const [download]=await Promise.all([page.waitForEvent("download"),
        present?saveBtn.evaluate(button=>button.click()):saveBtn.click()]);
      const pieces=[];for await(const part of await download.createReadStream()) pieces.push(part);
      const {savedAt,...project}=JSON.parse(Buffer.concat(pieces).toString("utf8"));
      return project;
    }
    async function load(bytes,sameName=false){
      const payload={name:sent,mimeType:"application/dxf",buffer:bytes};
      if(sameName) await openInput.setInputFiles(payload);
      else {
        const [chooser]=await Promise.all([page.waitForEvent("filechooser"),cmd("ImportCAD")]);
        await chooser.setFiles(payload);
      }
      await calibrate.waitFor();
      assert(await final.isDisabled(),"Unitless drawing must not be ready on arrival");
      assert.equal(await read.count(),0);
      assert.equal(await region.count(),0);
    }
    async function stage(note,fromBeginning=true){
      if(fromBeginning){
        await calibrate.click();
        await modal.getByRole("img",{name:"Mixed DXF Top endpoint preview"}).locator("path").waitFor({state:"attached"});
        assert.equal(await read.count(),0,"The unreviewed source must not show view control");
        await modal.getByRole("textbox",{name:"LINE number on current page",exact:true}).fill("1");
        for(const i of [0,1]){
          await modal.getByRole("combobox",{name:"Endpoint",exact:true}).selectOption(String(i));
          await btn("Pick named endpoint").click();
          await modal.getByText(`Picked ${i?"B":"A"}: original LINE 1 ${i?"end":"start"}.`,{exact:true}).waitFor();
        }
        await modal.getByRole("textbox",{name:"Known real length (unit required)"}).fill("6000 mm");
        await ref.fill(note);
      }
      await modal.getByRole("checkbox",{name:"I verified",exact:false}).check();
      assert(await final.isDisabled());
      await btn("Review scale and import inventory").click();
      await review.waitFor();
      assert.match(await review.innerText(),/Raw span 6000.*6 m.*0\.001 m\/raw unit.*4 LINE · 3 ARC · 1 TEXT/s);
      await read.waitFor();
      assert.equal(await region.count(),0,"A true scale review does not open the contour preview");
    }
    async function hold(){
      await page.evaluate(()=>window.__lateContourBrowserProof.arm());
      await read.click();
      await page.waitForFunction(()=>window.__lateContourBrowserProof.count()===1);
      assert.equal(await region.count(),0);
    }
    async function release(){
      const injected=await page.evaluate(async()=>{
        const proof=window.__lateContourBrowserProof;
        const old=proof.overlays();
        const delivered=proof.release();
        await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
        return {delivered,before:old,after:proof.overlays()};
      });
      assert.equal(injected.delivered,true,"A real held transport packet was delivered");
      assert.equal(injected.after,injected.before,"No stale contour overlay appeared, even temporarily");
      assert.equal(await region.count(),0);
    }

    const before=await save();
    assert.equal(before.curves.length,0);assert.equal(before.meshes.length,0);
    if(mode==="--full"){
      await load(drawing());
      await stage("Synthetic geometry review");
      await read.click();
      await select.waitFor();
      assert.equal(await select.inputValue(),"");
      assert.equal(await image.count(),0);
      await select.selectOption("contour-2");
      await image.waitFor();
      assert.match(await region.innerText(),/29\.497787 m².*1 inner loop/s);
      assert(!(await region.innerText()).includes(textMarker));
      const drawn=await image.locator("path").evaluate(path=>({
        count:path.getAttribute("d").match(/ A /g).length,
        hole:path.isPointInFill(new DOMPoint(.25,-.25)),
        rounded:path.isPointInFill(new DOMPoint(.93,-.25)),
      }));
      assert.deepEqual(drawn,{count:3,hole:false,rounded:true});
      assert.deepEqual(await save(),before,"Scale review and selected preview do not change Save");
      console.log("verified actual review, analytic rounded rim and hole, explicit candidate, Save unchanged");
      await close.click();

      await hold();
      await ref.fill("Edited synthetic reference invalidates the first review");
      await review.waitFor({state:"hidden"});
      await release();
      assert.deepEqual(await save(),before);
      await stage("Edited synthetic reference",false);

      await hold();
      await load(drawing(6500),true);
      await release();
      assert.deepEqual(await save(),before);
      await stage("Synthetic same-name replacement");

      await hold();
      await btn("Cancel").click();
      await modal.waitFor({state:"hidden"});
      await release();
      assert.deepEqual(await save(),before);
      assert.equal(await page.evaluate(()=>window.__lateContourBrowserProof.released()),3);
      console.log("verified three unique real held Worker replies after edited calibration, same-name file change and cancel");
    }

    await load(drawing(6500));
    await stage("Synthetic verified final adoption");
    await btn("Adopt scale in draft").click();
    assert.deepEqual(await save(),before,"Adopt-in-draft is not import");
    await final.click();
    await modal.waitFor({state:"hidden"});
    const after=await save();
    assert.equal(after.curves.length,7);
    assert.equal(after.curves.filter(c=>c.kind==="Arc").length,3);
    assert.equal(after.annotations.length,1);
    assert.equal(after.meshes.length,0);
    assert.deepEqual(after.curves[0].points,[{x:2,y:-3,z:.5},{x:8,y:-3,z:.5}]);
    assert.deepEqual(after.curves[1].points,[{x:0,y:0,z:.5},{x:6.5,y:0,z:.5}]);
    assert(!JSON.stringify(after).includes("tomo.mixed-dxf-contours"));
    assert(!JSON.stringify(after).includes("Synthetic verified final adoption"));
    assert(!JSON.stringify(after).includes("contour-2"));
    assert.equal(after.annotations[0].value,textMarker,"actual original annotation still imports along normal path");

    const changedKeys=[...new Set([...Object.keys(before),...Object.keys(after)])].filter(k=>
      JSON.stringify(before[k])!==JSON.stringify(after[k])).sort();
    console.log(JSON.stringify({stage:"actual-adoption-save",curves:after.curves.length,arc:3,
      annotations:after.annotations.length,meshes:after.meshes.length,changedKeys}));
    // Don't make a selection-history edit here: use the actual import's
    // selection. The CPU fixture separately checks one explicit ring edge.
    await cmd("TomoAI");
    const prompt=ai.getByRole("textbox",{name:"Natural-language plan prompt",exact:true});
    await prompt.fill("给我按照图纸建模");
    await ai.getByRole("button",{name:"Generate Plan",exact:true}).click();
    const aiEvidence=ai.getByRole("group",{name:"Local drawing evidence",exact:true});
    await aiEvidence.waitFor().catch(async e=>{
      const ui=await ai.isVisible()?await ai.innerText():"AI panel not open";
      throw Error(e.message+"; recent CAD log: "+(await log.allTextContents()).slice(-5).join(" | ")+
        "; AI UI: "+ui.replace(/\s+/g," ").slice(0,2400));
    });
    assert.equal(await prompt.inputValue(),"给我按照图纸建模","the original prompt entered the local drawing flow");
    assert.equal(await ai.getByRole("button",{name:"Confirm extrusion",exact:true}).count(),0);
    assert.equal(await aiEvidence.getByRole("textbox",{name:"Extrusion height (unit required)",exact:true}).count(),0);
    assert.equal(await aiEvidence.getByRole("button",{name:"Validate and preview extrusion",exact:true}).count(),0);
    const script=ai.getByRole("textbox",{name:"Command script (editable)",exact:true});
    for(const box of await script.all()) assert.equal(await box.inputValue(),"");
    const run=ai.getByRole("button",{name:"Run",exact:true});
    for(const button of await run.all()) assert.equal(await button.isDisabled(),true);
    assert.deepEqual(await save(),after,"The original mixed-DXF request creates no write or executable draft");
    console.log(JSON.stringify({stage:"no-mixed-ai-authority",message:(await aiEvidence.innerText()).replace(/\s+/g," "),
      commands:(await log.allTextContents()).slice(-4),meshCount:after.meshes.length,changedKeys:[]}));
    const undoRows=log.filter({hasText:"reverted the last change"});
    const previousUndo=await undoRows.count();
    await cmd("Undo");
    await undoRows.nth(previousUndo).waitFor({state:"attached"});
    assert.deepEqual(await save(),before,"one Undo restores the exact pre-import saved project");
    assert.deepEqual(outbound,[]);assert.deepEqual(errors,[]);assert.deepEqual(dialogs,[]);
    console.log(mode==="--full"
      ? "PASS real mixed App: reviewed contour/hole, no preview/late-write, normal adoption, no AI authority, one Undo, zero outbound"
      : "PASS real mixed App adoption-only: normal adopt, exact Chinese request has no draft or write, one Undo, zero outbound");
  }finally{await browser.close();}
}
main().catch(error=>{console.error(error);process.exitCode=1;});
