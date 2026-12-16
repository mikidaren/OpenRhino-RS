// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/sketchup-combined.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const loopback=new URL(process.argv[2]);
assert(loopback.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(loopback.hostname)&&!loopback.username&&!loopback.password);

async function replay(){
  console.log("START combined SketchUp tools Chromium");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1360,height:900},deviceScaleFactor:.67,locale:"en-US",
      acceptDownloads:true,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const address=new URL(route.request().url());
      if(address.origin===loopback.origin)return route.continue();
      outside.push(address.origin);return route.abort();
    });
    await context.addInitScript(()=>{
      localStorage.setItem("tomo3d.viewportInteraction.v1","sketchup");
      localStorage.setItem("tomo.workbench.layout.v1","viewport");
    });
    const page=await context.newPage();page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||75000));
    page.on("pageerror",error=>errors.push(error.message));
    const response=await page.goto(loopback.href,{waitUntil:"domcontentloaded",timeout:180000});assert(response?.ok());
    const canvas=page.locator("canvas[data-model-viewport]").first();
    await canvas.waitFor({state:"visible",timeout:150000});
    const frame=()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    const tray=page.getByRole("complementary",{name:"Default Tray",exact:true});
    const open=page.getByRole("button",{name:"Open Default Tray",exact:true});
    const button=name=>tray.getByRole("button",{name,exact:true});
    const tool=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
    const status=page.locator("[data-whole-object-paint]");
    const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
    const prompt=page.locator(".command-bar__prompt-text");
    async function click(locator,x=.5,y=.5){
      await locator.waitFor({state:"visible"});assert(await locator.isEnabled());
      await locator.evaluate(el=>el.scrollIntoView({block:"nearest",inline:"nearest"}));
      const b=await locator.boundingBox();assert(b);
      const point=[b.x+b.width*x,b.y+b.height*y];
      assert(await locator.evaluate((el,[a,c])=>el.contains(document.elementFromPoint(a,c)),point),"actual mouse must hit intended visible control");
      await page.mouse.click(...point);
    }
    async function command(text){await input.fill(text);await input.press("Enter");}
    async function last(text){
      await logs.last().filter({hasText:text}).waitFor({state:"attached"}).catch(async ex=>{
        throw Error(ex.message+"; last workbench messages: "+(await logs.allTextContents()).slice(-8).join(" | "));
      });
    }
    async function save(){
      const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const chunk of await download.createReadStream())chunks.push(chunk);
      const {savedAt,...rest}=JSON.parse(Buffer.concat(chunks).toString("utf8"));return rest;
    }
    async function dimensions(){
      await frame();
      return canvas.evaluate(el=>{
        const p=el.getBoundingClientRect();
        return {left:p.left,top:p.top,width:p.width,height:p.height,pixelWidth:el.width,pixelHeight:el.height};
      });
    }
    await canvas.evaluate(el=>{window.combinedOriginalModelCanvas=el;});
    await tray.waitFor({timeout:120000});
    await command("Top");await last("Viewport: Top.");
    await command("CPlane3Pt Origin=0,0,0 XPoint=1,0,0 YPoint=0,1,1");await last(/CPlane: 3-Point/);
    const baseline=await save();
    assert.equal(baseline.curves.length,0);assert.equal(baseline.meshes.length,0);
    assert.equal(await button("Pin tray").getAttribute("aria-pressed"),"true");
    const pinned=await dimensions();
    await click(button("Pin tray"));
    assert.equal(await button("Pin tray").getAttribute("aria-pressed"),"false");
    const widePeek=await dimensions();
    assert(widePeek.width>pinned.width,"unpinning exposes the previously docked model display area");
    await click(button("Close tray"));await tray.waitFor({state:"hidden"});
    assert.deepEqual(await dimensions(),widePeek,"wide closed and floating peek have identical canvas dimensions");

    await page.setViewportSize({width:760,height:585});
    const narrowClosed=await dimensions();
    await open.press("Enter");await tray.waitFor();
    const narrowPeek=await dimensions();
    assert.deepEqual(narrowPeek,narrowClosed,"narrow floating peek does not reflow or resize drawing buffer");
    assert(await canvas.evaluate(el=>el===window.combinedOriginalModelCanvas),"layout open/close never remounts the model canvas");
    console.log("Combined viewport remains the same canvas and size in wide/narrow floating peek");

    const materials=button("Materials");
    if(await materials.getAttribute("aria-expanded")!=="true")await click(materials);
    await click(button("Terracotta"));
    await click(button("Paint one whole object"));
    await status.waitFor({state:"visible"});
    await page.keyboard.press("Escape");
    await status.waitFor({state:"detached"});
    // The pointer leaves the floating tray for arc. Its autohide must not
    // take the click or change the stable canvas coordinates.
    await click(tool.getByRole("button",{name:"Center arc",exact:true}));
    await prompt.filter({hasText:"Center of arc:"}).waitFor({state:"attached"});
    await tray.waitFor({state:"hidden"});
    assert.deepEqual(await dimensions(),narrowClosed,"tool handoff does not move or resize the canvas");
    await click(canvas,.43,.57);
    await prompt.filter({hasText:"Arc start point:"}).waitFor({state:"attached"});
    await click(canvas,.59,.57);
    await prompt.filter({hasText:"Arc end direction:"}).waitFor({state:"attached"});
    await click(canvas,.43,.39);
    await last(/ArcCenter: radius.+90\.0° CCW/);
    const appended=await save();
    assert.equal(appended.meshes.length,0,"the cancelled brush makes no geometry");
    assert.equal(appended.curves.length,1,"the left tool alone adds the arc");
    const arc=appended.curves[0];
    assert.equal(arc.kind,"Arc");assert(arc.points.length>10 && arc.points.every(p=>Math.abs(p.y-p.z)<1e-8));
    await page.keyboard.press("Control+z");await last("Undo — reverted the last change");
    assert.deepEqual(await save(),baseline,"one Undo restores the complete project before the tray/brush/arc sequence");
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
    console.log("PASS combined layout + brush handoff + actual tilted Center Arc + one unchanged-document Undo");
  }finally{await browser.close();}
}
replay().catch(error=>{console.error(error);process.exitCode=1;});
