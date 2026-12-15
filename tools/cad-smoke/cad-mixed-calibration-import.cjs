// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium \
//   node tools/cad-smoke/cad-mixed-calibration-import.cjs http://127.0.0.1:5173/
const assert=require("node:assert/strict");
const fs=require("node:fs");
const path=require("node:path");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) && !url.username && !url.password);
const fixture=fs.readFileSync(path.resolve(__dirname,"../../apps/desktop/src/cad/fixtures/calibration-line-arc-text.dxf"),"utf8");
const add=(record)=>fixture.replace("0\nENDSEC\n0\nEOF","0\n"+record+"\n0\nENDSEC\n0\nEOF");
const name="mixed-calibration.dxf";

async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1050,height:980},deviceScaleFactor:2,locale:"en-US",serviceWorkers:"block"});
    const outside=[], errors=[], dialogs=[];
    await context.route("**/*",r=>{
      const dst=new URL(r.request().url());
      if(dst.origin===url.origin) return r.continue();
      outside.push(dst.origin);return r.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||35000));
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",d=>{
      dialogs.push(d.message());
      if(d.type()==="confirm" && /Replace the current project/.test(d.message())) void d.accept();
      else void d.dismiss();
    });
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input");
    const logs=page.locator(".command-bar__log-text");
    const modal=page.getByRole("dialog",{name:"Import CAD Layers"});
    const final=modal.getByRole("button",{name:"Import CAD",exact:true});
    const init=modal.getByRole("button",{name:"Calibrate mixed DXF with a known length (two points)",exact:true});
    const src=modal.getByRole("group",{name:"Mixed calibration review",exact:true});
    const diagram=modal.getByRole("img",{name:"Mixed DXF Top endpoint preview"});
    const consent=modal.getByRole("checkbox",{name:"I verified",exact:false});
    const length=modal.getByRole("textbox",{name:"Known real length (unit required)"});
    const adopt=modal.getByRole("button",{name:"Adopt scale in draft"});
    const review=modal.getByRole("button",{name:"Review scale and import inventory"});
    const ai=page.getByRole("dialog",{name:"TOMO AI · Design Copilot"});
    const saveButton=page.getByRole("button",{name:"Save",exact:true}).first();
    const selection=page.getByLabel("Import CAD .dxf or .dwg file",{exact:true});
    async function command(text){await input.fill(text);await input.press("Enter");}
    async function save(){
      const pending=await modal.isVisible();
      const [download]=await Promise.all([page.waitForEvent("download"),
        pending ? saveButton.evaluate(button=>button.click()) : saveButton.click()]);
      const files=[];for await(const part of await download.createReadStream()) files.push(part);
      const {savedAt,...project}=JSON.parse(Buffer.concat(files).toString("utf8"));
      return project;
    }
    async function load(text=fixture,noChooser=false){
      const payload={name,mimeType:"application/dxf",buffer:Buffer.from(text)};
      if(noChooser) await selection.setInputFiles(payload);
      else {
        const [picker]=await Promise.all([page.waitForEvent("filechooser"),command("ImportCAD")]);
        await picker.setFiles(payload);
      }
      await modal.getByText(name,{exact:true}).first().waitFor();
      assert(await final.isDisabled(),"A source with undeclared units is not importable on arrival");
    }
    async function openProject(project,fileName){
      const picker=page.getByLabel("Open TOMO3D project",{exact:true});
      await picker.setInputFiles({name:fileName,mimeType:"application/json",
        buffer:Buffer.from(JSON.stringify({...project,savedAt:new Date(0).toISOString()}))});
      await logs.filter({hasText:new RegExp("Opened project.*"+fileName)}).last().waitFor({state:"attached"}).catch(async e=>{
        throw Error(e.message+"; current workbench log: "+(await logs.allTextContents()).slice(-5).join(" | "));
      });
      await modal.waitFor({state:"hidden"});
    }
    async function pickFirst(){
      await diagram.locator("path").waitFor({state:"attached"});
      await diagram.scrollIntoViewIfNeeded();
      const [x,y]=await diagram.evaluate(svg=>{
        const point=svg.querySelector("path").getPointAtLength(0).matrixTransform(svg.getScreenCTM());
        return [point.x+7,point.y];
      });
      await page.mouse.click(x,y);
      await modal.getByText("Picked A: original LINE 1 start.",{exact:true}).waitFor();
    }
    async function draft(){
      await init.click();
      await pickFirst();
      await modal.getByRole("combobox",{name:"Endpoint",exact:true}).selectOption("1");
      await modal.getByRole("button",{name:"Pick named endpoint",exact:true}).click();
      await modal.getByText("Picked B: original LINE 1 end.",{exact:true}).waitFor();
      await length.fill("6000");
      await modal.getByRole("textbox",{name:"Evidence reference"}).fill("Synthetic verified six-metre span");
      assert(await consent.isDisabled());
      await length.fill("6000 mm");
      await consent.check();
      assert(await final.isDisabled());
      await review.click();
      await src.waitFor();
      assert.match(await src.innerText(),/Raw span 6000.*6 m.*0\.001 m\/raw unit/s);
      assert.match(await src.innerText(),/1 LINE · 1 ARC · 1 TEXT/s);
      assert(await final.isDisabled(),"a review is not an adoption");
      await adopt.click();
      assert(await final.isEnabled());
    }

    await command("Box 1 1 1");
    await logs.filter({hasText:/Created Box on layer/}).last().waitFor();
    const base=await save();
    assert.equal(base.meshes.length,1);
    assert.equal(base.curves.length,0);
    assert.equal(base.annotations.length,0);
    for(let i=0;i<3;i++){
      const a=base.meshes[0].positions.map(p=>p[i]);
      assert.equal(Math.max(...a)-Math.min(...a),1);
    }
    await load();
    await draft();
    assert.deepEqual(await save(),base,"draft adoption does not write geometry, layers, or annotations");
    const witnessLayer=modal.locator("label").filter({hasText:"WITNESS"}).getByRole("checkbox");
    await witnessLayer.uncheck();
    assert(await final.isDisabled(),"changing the proposed layer set immediately revokes the mixed draft");
    assert(await init.isDisabled(),"strict mixed calibration requires the complete drawing");
    assert.equal(await diagram.count(),0);
    await witnessLayer.check();
    assert(await final.isDisabled(),"reselecting the layer never restores a revoked receipt");
    await draft();
    await modal.getByRole("button",{name:"Cancel",exact:true}).click();
    await modal.waitFor({state:"hidden"});
    assert.deepEqual(await save(),base,"Cancel does not write anything");

    await load();
    await draft();
    await load(fixture.replace("门 A-01","门 B-02"),true);
    assert.equal(await diagram.count(),0,"same-name file replacement expires all prior witnesses");
    await draft();
    await openProject(base,"before-import.tomo3d.json");
    const reopened=await save();
    assert.deepEqual(reopened.meshes,base.meshes);
    assert.deepEqual(reopened.curves,base.curves);
    assert.deepEqual(reopened.annotations,base.annotations);

    await load();
    await draft();
    await length.fill("6200 mm");
    assert(await final.isDisabled(),"editing a draft revokes the old review receipt");
    await length.fill("6000 mm");
    await consent.check();
    await review.click();
    await src.waitFor();
    await adopt.click();
    await final.evaluate(button=>{button.click();button.click();});
    await modal.waitFor({state:"hidden"});
    const saved=await save();
    assert.deepEqual(saved.meshes,reopened.meshes,"existing 1 metre Box geometry unchanged");
    assert.equal(saved.curves.length,2);
    const line=saved.curves.find(c=>c.kind==="Line"), arc=saved.curves.find(c=>c.kind==="Arc");
    assert.deepEqual(line.points,[{x:2,y:1.5,z:.75},{x:8,y:1.5,z:.75}]);
    assert.equal(line.layer,"WITNESS");
    assert.equal(arc.layer,"CURVES");
    assert.equal(arc.closed,false);
    assert(arc.points.length>16);
    for(const [i,{x,y,z}] of arc.points.entries()){
      const angle=(330+60*i/(arc.points.length-1))*Math.PI/180;
      assert(Math.abs(x-(3.2+1.2*Math.cos(angle)))<1e-10);
      assert(Math.abs(y-(-2.5+1.2*Math.sin(angle)))<1e-10);
      assert.equal(z,.75);
    }
    assert.equal(saved.annotations.length,1);
    const note=saved.annotations[0];
    assert.equal(note.kind,"text");assert.equal(note.layer,"NOTES");
    assert.equal(note.value,"门 A-01  6000 mm");assert.equal(note.height,.25);assert.equal(note.rotation,-12.5);
    assert.deepEqual(note.insertion,{x:9,y:-1.25,z:.75});
    assert(!JSON.stringify(saved).includes("Synthetic verified six-metre span"),"calibration witness not persisted");
    assert.equal(new Set([...saved.curves.map(c=>c.id),note.id]).size,3);

    await command("TomoAI");
    await ai.getByRole("textbox",{name:"Natural-language plan prompt"}).fill("给我按照图纸建模");
    await ai.getByRole("button",{name:"Generate Plan"}).click();
    await ai.getByText("Drawing units are not verified.",{exact:false}).waitFor();
    assert.equal(await ai.getByRole("button",{name:"Confirm extrusion",exact:true}).count(),0);
    await ai.getByRole("button",{name:"Close",exact:true}).click();
    assert.deepEqual(await save(),saved);
    await command("Undo");
    await logs.last().filter({hasText:"reverted the last change"}).waitFor();
    assert.deepEqual(await save(),reopened,"one Undo removes annotation, curves, and imported layers together");

    let testedManualFallback=false;
    for(const entry of [
      "XLINE\n5\nAA\n8\nNOTES\n10\n100\n20\n100\n30\n0\n11\n1\n21\n0\n31\n0",
      "ATTDEF\n5\nAB\n8\nNOTES\n10\n0\n20\n0\n30\n0\n40\n100\n1\nExample\n2\nTAG",
    ]){
      await load(add(entry));
      await modal.getByText("This file could not be fully verified for mixed calibration.",{exact:false}).waitFor();
      assert.equal(await init.count(),0);
      assert(await final.isDisabled());
      if(!testedManualFallback){
        testedManualFallback=true;
        await modal.getByLabel("Unit Scale",{exact:false}).selectOption("0.001");
        await final.click();
        await modal.waitFor({state:"hidden"});
        const ordinary=await save();
        assert.deepEqual(ordinary.meshes,reopened.meshes);
        assert.equal(ordinary.curves.length,2,"unsupported mixed calibration does not remove ordinary supported entities");
        assert.equal(ordinary.annotations.length,1);
        await command("Undo");
        await logs.last().filter({hasText:"reverted the last change"}).waitFor();
      }else await modal.getByRole("button",{name:"Cancel",exact:true}).click();
      assert.deepEqual(await save(),reopened);
    }

    await openProject(saved,"after-import.tomo3d.json");
    const savedAgain=await save();
    assert.deepEqual(savedAgain.meshes,saved.meshes);
    assert.deepEqual(savedAgain.curves,saved.curves);
    assert.deepEqual(savedAgain.annotations,saved.annotations);
    assert(!JSON.stringify(savedAgain).includes("Synthetic verified six-metre span"));
    assert.equal(dialogs.length,2,"only the two explicit synthetic project opens may prompt");
    assert.deepEqual(outside,[]);assert.deepEqual(errors,[]);
    console.log("PASS mixed DXF real UI: worker pointer/keyboard, draft/cancel/reopen/refusal, 6 m line, scaled Arc/TEXT, 1 m Box, single atomic Undo, save/reopen, no new AI authority or outbound requests");
  }finally{await browser.close();}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
