// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium `
//   node tools/cad-smoke/cad-calibration-import.cjs http://127.0.0.1:5173/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) &&
  !url.username && !url.password,"Use a trusted loopback TOMO3D server.");
const line=(x,y,u,v,z)=>[0,"LINE",8,"CAL",10,x,20,y,30,z,11,u,21,v,31,z];
const fixture=(x=1000,extra=[])=>Buffer.from([
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,0,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  ...line(x,2000,x+6000,2000,500),...extra,0,"ENDSEC",0,"EOF",""
].join("\n"));

async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1070,height:900},deviceScaleFactor:2,
      locale:"en-US",serviceWorkers:"block"});
    const external=[];
    await context.route("**/*",route=>{
      const dst=new URL(route.request().url());
      if(dst.origin===url.origin) return route.continue();
      external.push(dst.origin);return route.abort();
    });
    const page=await context.newPage();
    const errors=[];
    page.on("pageerror",e=>errors.push(e.message));
    const confirmationMessages=[];
    page.on("dialog",dialog=>{
      confirmationMessages.push(dialog.message());
      if(dialog.type()==="confirm" && /Replace the current project/.test(dialog.message())) void dialog.accept();
      else void dialog.dismiss();
    });
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||40000));
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input");
    const rows=page.locator(".command-bar__log-text");
    const modal=page.getByRole("dialog",{name:"Import CAD Layers"});
    const final=modal.getByRole("button",{name:"Import CAD",exact:true});
    const calibrate=modal.getByRole("button",{name:"Calibrate with a known length (two points)",exact:true});
    const preview=modal.getByRole("img",{name:"Unscaled Top preview"});
    const adopt=modal.getByRole("button",{name:"Adopt scale in draft"});
    const length=modal.getByRole("textbox",{name:"Known real length (unit required)"});
    const verified=modal.getByRole("checkbox",{name:"I verified",exact:false});
    const review=modal.getByRole("group",{name:"Calibration review"});
    const saveButton=page.getByRole("button",{name:"Save",exact:true}).first();
    const command=async text=>{ await input.fill(text); await input.press("Enter"); };
    async function save(){
      // While the importer is modal a real Save control still exists in the
      // background. Activate its handler directly to inspect a saved snapshot
      // before confirming; this does not bypass the import/write path.
      const pending=await modal.isVisible();
      const [dl]=await Promise.all([page.waitForEvent("download"),
        pending ? saveButton.evaluate(button=>button.click()) : saveButton.click()]);
      const parts=[];for await(const part of await dl.createReadStream()) parts.push(part);
      const {savedAt,...result}=JSON.parse(Buffer.concat(parts).toString("utf8"));
      return result;
    }
    const dxfInput=page.getByLabel("Import CAD .dxf or .dwg file",{exact:true});
    async function load(bytes=fixture(),fromChooser=true){
      const payload={name:"unitless-calibration.dxf",mimeType:"application/dxf",buffer:bytes};
      if(fromChooser){
        const [picker]=await Promise.all([page.waitForEvent("filechooser"),command("ImportCAD")]);
        await picker.setFiles(payload);
      } else await dxfInput.setInputFiles(payload);
      await modal.waitFor();
      assert(await final.isDisabled(),"a unitless file must not be ready on arrival");
    }
    async function selectEnd(end){
      await modal.getByRole("textbox",{name:"Raw record number"}).fill("1");
      await modal.getByRole("combobox",{name:"Endpoint",exact:true}).selectOption(end);
      await modal.getByRole("button",{name:"Pick named endpoint"}).click();
    }
    async function mark(width){
      await page.setViewportSize({width,height:900});
      await preview.scrollIntoViewIfNeeded();
      const [x,y]=await preview.evaluate(svg=>{
        const v=new DOMPoint(40,400).matrixTransform(svg.getScreenCTM());return [v.x+7,v.y];
      });
      await page.mouse.click(x,y);
      await modal.getByText("Picked A: record #1, Start.",{exact:true}).waitFor();
      await selectEnd("1");
      await modal.getByText("Picked B: record #1, End.",{exact:true}).waitFor();
    }
    async function draft(width=1070){
      await calibrate.click();
      await preview.waitFor();
      await mark(width);
      await length.fill("6000");
      await modal.getByRole("textbox",{name:"Evidence reference"}).fill("Verified synthetic reference");
      assert(await verified.isDisabled());
      assert(await final.isDisabled());
      await length.fill("6000 mm");
      await verified.check();
      assert.match(await review.innerText(),/Raw span 6000.*6 m known length.*0\.001 m\/raw unit/s);
      assert(await final.isDisabled(),"verification is not adoption or import");
      await adopt.click();
      assert(await final.isEnabled());
    }
    await command("Box 1 1 1");
    await rows.filter({hasText:/Created Box on layer/}).last().waitFor();
    const base=await save();
    assert.equal(base.meshes.length,1);
    assert.equal(base.curves.length,0);
    for(let i=0;i<3;i++){
      const values=base.meshes[0].positions.map(p=>p[i]);
      assert.equal(Math.max(...values)-Math.min(...values),1,"existing Box must be 1 m per side");
    }

    await load();
    await draft();
    assert.deepEqual(await save(),base,"adopting a known length does not write");
    await modal.getByRole("button",{name:"Cancel",exact:true}).click();
    await modal.waitFor({state:"hidden"});
    assert.deepEqual(await save(),base,"Cancel discards the draft");

    await load();
    await draft();
    await load(fixture(4000),false);
    assert.equal(await preview.count(),0,"same-name replacement revoked the old preview");
    assert.deepEqual(await save(),base,"selecting another DXF does not write");

    await draft(450);
    await page.setViewportSize({width:1070,height:900});
    const generic=page.getByLabel("Open TOMO3D project",{exact:true});
    await generic.setInputFiles({name:"reopen.tomo3d.json",mimeType:"application/json",
      buffer:Buffer.from(JSON.stringify({...base,savedAt:new Date(0).toISOString()}))});
    await rows.filter({hasText:"Opened project"}).last().waitFor({state:"attached"}).catch(async error=>{
      throw Error(`${error.message}\nRecent workbench log: ${(await rows.allTextContents()).slice(-8).join(" | ")}`);
    });
    await modal.waitFor({state:"hidden"});
    const reopened=await save();
    assert.deepEqual(reopened.meshes,base.meshes);
    assert.deepEqual(reopened.curves,base.curves);

    await load();
    await draft(450);
    await length.fill("6100 mm");
    assert(await final.isDisabled(),"editing the witness revokes adoption");
    await length.fill("6000 mm");
    await verified.check();
    await adopt.click();
    await final.click();
    await modal.waitFor({state:"hidden"});
    await rows.filter({hasText:"Calibration: raw span 6000 = known 6 m at 0.001 m/raw unit"}).last().waitFor({state:"attached"});
    await page.setViewportSize({width:1070,height:900});
    const imported=await save();
    assert.deepEqual(imported.meshes,reopened.meshes,"calibration must not scale existing geometry");
    assert.equal(imported.curves.length,1);
    assert.equal(imported.curves[0].kind,"Line");
    assert.deepEqual(imported.curves[0].points,[{x:1,y:2,z:.5},{x:7,y:2,z:.5}],"single 6 m line at scaled source coordinates, not centered");
    assert(!JSON.stringify(imported).includes("Verified synthetic reference"),"evidence reference was not persisted");

    await command("TomoAI");
    const ai=page.getByRole("dialog",{name:"TOMO AI · Design Copilot"});
    await ai.getByRole("textbox",{name:"Natural-language plan prompt"}).fill("给我按照图纸建模");
    await ai.getByRole("button",{name:"Generate Plan"}).click();
    await ai.getByText("Drawing units are not verified.",{exact:false}).waitFor();
    const draftScript=ai.getByRole("textbox",{name:"Command script (editable)"});
    if(await draftScript.count()) assert.equal(await draftScript.inputValue(),"");
    assert.equal(await ai.getByRole("button",{name:"Confirm extrusion",exact:true}).count(),0);
    const run=ai.getByRole("button",{name:"Run",exact:true});
    if(await run.count()) assert(await run.isDisabled());
    assert.deepEqual(await save(),imported,"AI must not use the import scale as evidence");
    await command("Undo");
    await rows.last().filter({hasText:"reverted the last change"}).waitFor();
    assert.deepEqual(await save(),reopened,"one Undo removes all new CAD entities and layer changes together");

    await load(fixture(1000,[0,"XLINE",8,"CAL",10,100,20,100,30,0,11,1,21,0,31,0]));
    if(await calibrate.count()){
      await calibrate.click();
      await modal.getByText("Cannot prove raw LINE endpoints",{exact:false}).waitFor();
    }
    assert(await final.isDisabled(),"skipped source entities cannot silently turn a mixed drawing into a calibration pilot");
    await modal.getByRole("button",{name:"Cancel",exact:true}).click();
    assert.deepEqual(await save(),reopened);
    assert.equal(confirmationMessages.length,1,"only the synthetic project reopen may prompt");
    assert.deepEqual(errors,[]);
    assert.deepEqual(external,[]);
    console.log("PASS real CAD import: draft-only adoption, Cancel/same-name file/Open invalidation, 7 CSS px at two widths with DPR 2, single 6 m calibrated LINE, 1 m Box preserved, no AI authority, one Undo, XLINE refusal, zero outbound requests");
  }finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
