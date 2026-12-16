// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/sketchup-object-brush.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);
const startup=Number(process.env.CAD_STARTUP_MS||180000);
const timeout=Number(process.env.CAD_TIMEOUT_MS||65000);

async function run(){
  console.log("START whole-object brush Chromium");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1360,height:906},deviceScaleFactor:.67,locale:"en-US",acceptDownloads:true,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const target=new URL(route.request().url());
      if(target.origin===url.origin)return route.continue();
      outside.push(target.origin);return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(timeout);
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",dialog=>{
      if(dialog.type()==="confirm"&&/Replace the current project/.test(dialog.message()))void dialog.accept();
      else {errors.push(dialog.message());void dialog.dismiss();}
    });
    const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:startup});
    assert(response?.ok());
    const canvas=page.locator(".viewport3d canvas").first();
    await canvas.waitFor({state:"visible",timeout:startup});
    const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
    const tool=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
    const tray=page.getByRole("complementary",{name:"Default Tray",exact:true});
    const button=name=>tray.getByRole("button",{name,exact:true});
    const hero=tray.locator(".su-materials__hero");
    const brush=button("Paint one whole object");
    const active=page.locator("[data-whole-object-paint]");
    async function command(raw){await input.fill(raw);await input.press("Enter");}
    async function last(needle){
      await logs.last().filter({hasText:needle}).waitFor({state:"attached"}).catch(async err=>{
        throw Error(err.message+"; last logs "+(await logs.allTextContents()).slice(-8).join(" | "));
      });
    }
    async function click(locator){
      await locator.waitFor({state:"visible"});
      assert(await locator.isEnabled());
      await locator.evaluate(el=>el.scrollIntoView({block:"nearest",inline:"nearest"}));
      const bounds=await locator.boundingBox();
      assert(bounds);
      const xy=[bounds.x+bounds.width/2,bounds.y+bounds.height/2];
      assert(await locator.evaluate((el,[x,y])=>el.contains(document.elementFromPoint(x,y)),xy));
      await page.mouse.click(...xy);
    }
    async function viewport(x,y){
      const bounds=await canvas.boundingBox();
      assert(bounds&&bounds.width>320&&bounds.height>200);
      const xy=[bounds.x+bounds.width*x,bounds.y+bounds.height*y];
      assert(await canvas.evaluate((el,[a,b])=>document.elementFromPoint(a,b)===el,xy),"pick is really on the model canvas");
      await page.mouse.click(...xy);
    }
    async function save(){
      const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const chunk of await download.createReadStream())chunks.push(chunk);
      const {savedAt,...file}=JSON.parse(Buffer.concat(chunks).toString("utf8"));return file;
    }
    async function armed(){
      await click(brush);
      await active.filter({hasText:"paint the whole object"}).waitFor();
    }
    await page.getByRole("combobox",{name:"Controls",exact:true}).selectOption("sketchup");
    await click(tool.getByRole("button",{name:"Paint bucket",exact:true}));
    await tray.getByRole("group",{name:"Material swatches",exact:true}).waitFor();
    await command("Box Width=7 Depth=7 Height=3 Center=-9,0,1.5");
    await last(/Created Box on layer/);
    const [source]= (await save()).meshes;
    await tray.getByRole("combobox",{name:"Collection",exact:true}).selectOption("surfaces");
    await click(button("Low-E Glass"));
    await click(button("Apply to selection"));
    const paintedSource=(await save()).meshes.find(mesh=>mesh.id===source.id);
    assert(paintedSource.opacity>0 && paintedSource.opacity<1,"sample that was applied has actual persisted alpha");
    assert.equal(Number(await hero.getAttribute("data-opacity")),Math.max(.08,Math.min(.98,paintedSource.opacity)));
    await command("Box Width=7 Depth=7 Height=4 Center=9,0,2");
    await last(/Created Box 2 on layer/);
    await command("Top");
    await last("Viewport: Top.");
    await command("ZoomExtents");
    await last("ZoomExtents: fitting all objects in view.");
    await page.waitForTimeout(350);
    await tray.getByRole("combobox",{name:"Collection",exact:true}).selectOption("colors");
    await click(button("Terracotta")); // prove the following material is picked from a real mesh, not old UI choice
    assert.equal(await hero.getAttribute("data-color"),"#be6a50");
    await click(button("Pick material from object"));
    await viewport(.25,.5);
    await tray.getByText("Low-E Glass",{exact:true}).waitFor();
    assert.equal(await hero.getAttribute("data-color"),"#9fc9da");
    const before=await save();
    assert.equal(before.meshes.length,2);
    const target=before.meshes.find(mesh=>mesh.id!==source.id);
    assert(target&&target.color.join()!==paintedSource.color.join());
    console.log("A real translucent source was sampled from the viewport, not taken from the current swatch");

    await armed();
    await viewport(.5,.15);
    await active.waitFor({state:"detached"});
    assert.deepEqual(await save(),before,"empty click cannot apply to preselected target");

    await viewport(.25,.5); // select the source, then click a DIFFERENT object with the brush
    await armed();
    await viewport(.75,.5);
    await active.waitFor({state:"detached"});
    await last("Material applied to the whole object that was clicked.");
    const after=await save();
    const changed=after.meshes.find(mesh=>mesh.id===target.id);
    assert.deepEqual(after.meshes.find(mesh=>mesh.id===source.id),paintedSource,"source was not repainted");
    assert.deepEqual(changed.positions,target.positions);assert.deepEqual(changed.indices,target.indices);
    assert.deepEqual(changed.color,paintedSource.color);
    for(const channel of ["opacity","roughness","metalness"])assert.equal(changed[channel],paintedSource[channel],channel);
    assert.equal(after.archPropsMap[target.id].customOpacity,before.archPropsMap[source.id].customOpacity);
    await page.keyboard.press("Control+z");
    await last("Undo — reverted the last change");
    assert.deepEqual(await save(),before,"one Undo restores the whole pre-paint document");

    await armed();
    await page.keyboard.press("Escape");
    await active.waitFor({state:"detached"});
    assert.deepEqual(await save(),before,"Esc cancels before any viewport hit");
    await armed();
    await viewport(.5,.15);
    await active.waitFor({state:"detached"});
    await page.keyboard.press("Control+y");
    await last("Redo — reapplied the undone change");
    assert.deepEqual(await save(),after,"Esc and empty hits did not consume or clear redo history");
    await page.keyboard.press("Control+z");
    await last("Undo — reverted the last change");
    assert.deepEqual(await save(),before);

    await armed();
    await command("Box Width=2 Depth=2 Height=1 Center=0,-12,.5");
    await last(/Created Box 3 on layer/);
    await active.waitFor({state:"detached"});
    const staleBaseline=await save();
    await viewport(.75,.5);
    assert.deepEqual(await save(),staleBaseline,"document revision revokes old brush without any new write");
    console.log("Actual miss and Esc preserve history; a document revision revokes the old hit lease");

    // Real Open: cloned synthetic box geometry has two separate persisted
    // objects at the same plan XY but distinct realized depth. Preserve them
    // under unique IDs and retain an ordinary selected back object.
    const frontId="brush-front-synthetic";
    const back={...target,name:"BrushBack"};
    const raised=points=>points.map(([x,y,z])=>[x,y,z+10]);
    const foreground={...target,id:frontId,name:"BrushFront",positions:raised(target.positions),edges:raised(target.edges)};
    assert(Math.min(...foreground.positions.map(p=>p[2]))>Math.max(...back.positions.map(p=>p[2])));
    const stacked={...before,name:"BrushDepthFixture",meshes:[paintedSource,back,foreground],
      archPropsMap:{...before.archPropsMap,[frontId]:before.archPropsMap[target.id]},
      hiddenMeshIds:[],lockedMeshIds:[frontId]};
    async function reopen(project,filename){
      await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
        name:filename,mimeType:"application/json",buffer:Buffer.from(JSON.stringify({...project,savedAt:"2026-01-01T00:00:00.000Z"})),
      });
      await last(new RegExp("Opened project.*"+filename));
      await command("Top");await last("Viewport: Top.");
      await command("ZoomExtents");await last("ZoomExtents: fitting all objects in view.");
      await page.waitForTimeout(350);
    }
    await armed(); // the old material-arm ticket must die on Open
    await reopen(stacked,"locked-depth.openrhino.json");
    await active.waitFor({state:"detached"});
    const loaded=await save();
    assert(loaded.lockedMeshIds.includes(frontId));
    await viewport(.75,.5);
    assert.deepEqual(await save(),loaded,"Open revokes the old arm; click cannot write in replacement document");
    await click(tool.getByRole("button",{name:"Paint bucket",exact:true}));
    await tray.getByRole("combobox",{name:"Collection",exact:true}).selectOption("colors");
    await click(button("Terracotta"));
    await command("SelName Name=BrushBack");
    await last(/SelName “brushback”: 1 object/);
    await armed();
    await viewport(.75,.5);
    await active.waitFor({state:"detached"});
    assert.deepEqual(await save(),loaded,"locked real front occludes the selected background instead of painting through");
    console.log("Locked foreground blocked the actual depth hit; explicitly selected background did not get a fallback write");

    await reopen({...stacked,lockedMeshIds:[]},"unlocked-depth.openrhino.json");
    const unlocked=await save();
    await click(tool.getByRole("button",{name:"Paint bucket",exact:true}));
    await tray.getByRole("combobox",{name:"Collection",exact:true}).selectOption("colors");
    await click(button("Terracotta"));
    await command("SelName Name=BrushBack");
    await last(/SelName “brushback”: 1 object/);
    await armed();
    await click(button("Close tray"));
    await active.waitFor({state:"detached"});
    await viewport(.75,.5);
    assert.deepEqual(await save(),unlocked,"closing the right tray cancels, and the next canvas press is not swallowed by a stale brush");
    await click(tool.getByRole("button",{name:"Paint bucket",exact:true}));
    await tray.getByRole("combobox",{name:"Collection",exact:true}).selectOption("colors");
    await click(button("Terracotta"));
    await command("SelName Name=BrushBack");
    await last(/SelName “brushback”: 1 object/);
    await armed();
    await viewport(.75,.5);
    await active.waitFor({state:"detached"});
    await last("Material applied to the whole object that was clicked.");
    const frontPainted=await save();
    for(const mesh of unlocked.meshes.filter(mesh=>mesh.id!==frontId))
      assert.deepEqual(frontPainted.meshes.find(next=>next.id===mesh.id),mesh,"only the front hit ID can be painted");
    const changedFront=frontPainted.meshes.find(mesh=>mesh.id===frontId);
    assert.equal(changedFront.name,"BrushFront","painting does not rename an object");
    assert.deepEqual(changedFront.color,[190,106,80]);
    assert.deepEqual(changedFront.positions,unlocked.meshes.find(mesh=>mesh.id===frontId).positions);
    await page.keyboard.press("Control+z");
    await last("Undo — reverted the last change");
    assert.deepEqual(await save(),unlocked,"one Undo restores the depth fixture after actual front-pick paint");
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
    console.log("PASS whole-object brush: sampled alpha, actual front hit only, locked occlusion, one Undo, Esc/miss/revision/Open/tray-close safe");
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
