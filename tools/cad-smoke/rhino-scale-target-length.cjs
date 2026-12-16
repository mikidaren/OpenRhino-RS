// Requires loopback TOMO3D and playwright-core; uses only synthetic stock geometry.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
const url = new URL(process.argv[2]);
assert(url.protocol === "http:" && ["127.0.0.1", "localhost", "[::1]"].includes(url.hostname));
(async () => {
  const browser = await chromium.launch({ executablePath:process.env.CAD_CHROMIUM || undefined, headless:true,
    args:["--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  try {
    const context = await browser.newContext({acceptDownloads:true,locale:"en-US",viewport:{width:1280,height:840},serviceWorkers:"block"});
    const outside = [];
    await context.route("**/*", route => {
      const to = new URL(route.request().url());
      if (to.origin === url.origin) return route.continue();
      outside.push(to.origin);
      return route.abort();
    });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    page.setDefaultTimeout(45000);
    const response = await page.goto(url.href, {waitUntil:"domcontentloaded"});
    assert(response?.ok());
    const canvas = page.locator(".viewport3d canvas").first();
    await canvas.waitFor();
    const bar = page.locator(".command-bar__input");
    const logs = page.locator(".command-bar__log-text");
    const cmd = async line => { await bar.fill(line); await bar.press("Enter"); };
    const last = async text => logs.last().filter({hasText:text}).waitFor({state:"attached"});
    const status = async (text, mode) => page.locator(".command-bar__prompt-text").filter({hasText:text})
      .waitFor({state: mode === "sketchup" ? "attached" : "visible"});
    const save = async () => {
      const [file] = await Promise.all([page.waitForEvent("download"),cmd("Save")]);
      const chunks = [];
      for await (const chunk of await file.createReadStream()) chunks.push(chunk);
      const {savedAt,...project} = JSON.parse(Buffer.concat(chunks).toString("utf8"));
      return project;
    };
    await page.getByRole("combobox",{name:"Controls",exact:true}).selectOption("rhino");
    await cmd("Box Width=2 Depth=2 Height=2 Center=0,0,1");
    await last(/Created Box on layer/);
    const before = await save();
    assert.equal(before.meshes.length,1);
    const start = async (mode = "rhino") => {
      await cmd("SelAll");
      await cmd("Scale");
      await status("Base point (origin of scale)",mode);
      await cmd("0,0,0");
      await status("Scale factor or first reference point",mode);
      await cmd("2,0,0");
    };

    await start();
    const b = await canvas.boundingBox();
    assert(b);
    await page.mouse.move(b.x+b.width/2,b.y+b.height/2);
    await page.keyboard.press("Escape");
    assert.deepEqual(await save(),before,"Escape must leave no model/history write");

    await start();
    await cmd("5 m");
    await last(/Scale: ×2\.50? about/);
    const after = await save();
    assert.equal(after.meshes.length,1);
    assert.equal(after.meshes[0].id,before.meshes[0].id);
    assert.deepEqual(after.meshes[0].indices,before.meshes[0].indices);
    assert.deepEqual(after.meshes[0].positions,before.meshes[0].positions.map(p => p.map(x => x*2.5)));
    await page.keyboard.press("Control+z");
    await last("Undo — reverted the last change");
    assert.deepEqual(await save(),before,"one Undo restores original geometry/document");

    await start();
    await cmd("5");
    await last(/Scale: ×2\.50? about/);
    assert.deepEqual(await save(),after,"explicit metres and bare document metres match");
    await page.keyboard.press("Control+z");
    await last("Undo — reverted the last change");
    console.log("PASS Rhino Scale target length, save, undo and Escape");
    await page.getByRole("combobox",{name:"Controls",exact:true}).selectOption("sketchup");
    await page.getByRole("textbox",{name:"Measurements and command input",exact:true}).waitFor({state:"visible"});
    // SketchUp Measurements intentionally hides the inline Rhino prompt.
    await start("sketchup");
    await cmd("5");
    await last(/Scale: ×5\.00? about/);
    const sketch = await save();
    assert.equal(sketch.meshes[0].id,before.meshes[0].id);
    assert.deepEqual(sketch.meshes[0].positions,before.meshes[0].positions.map(p => p.map(x => x*5)),
      "SketchUp profile retains bare numeric multiplier");
    assert.deepEqual(errors,[]);
    assert.deepEqual(outside,[]);
    console.log("PASS real TOMO3D Chromium: ordinary Box, Scale 2 m reference to typed 5 m / 5, one Undo, Escape/canvas, saved geometry, and unchanged SketchUp ×5.");
  } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1;});
