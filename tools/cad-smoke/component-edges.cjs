// Trusted loopback only. node tools/cad-smoke/component-edges.cjs URL [box|solid|cap]
const assert = require("node:assert/strict");
const {chromium} = require("playwright-core");
const url = new URL(process.argv[2]);
const flow = process.argv[3] ?? "box";
assert(["box","solid","cap"].includes(flow));
assert(url.protocol === "http:" && ["127.0.0.1", "localhost", "[::1]"].includes(url.hostname) &&
  !url.username && !url.password);
async function run() {
  const browser = await chromium.launch({headless:true, executablePath:process.env.CAD_CHROMIUM || undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    const context = await browser.newContext({viewport:{width:1600,height:900},locale:"en-US",serviceWorkers:"block"});
    const offsite = [], errors = [];
    await context.route("**/*", route => {
      const origin = new URL(route.request().url()).origin;
      if (origin === url.origin) return route.continue();
      offsite.push(origin); return route.abort();
    });
    const page = await context.newPage();
    page.on("pageerror", error => errors.push(error.message));
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS || 40000));
    // Vite's cold module transform can outlast the interaction timeout on a
    // restarted worker. Wait for the app to actually paint; keep all gesture,
    // command, and model assertions on the normal action timeout.
    const bootTimeout = Number(process.env.CAD_BOOT_TIMEOUT_MS || 180000);
    await page.goto(url.href, {waitUntil:"domcontentloaded",timeout:bootTimeout});
    const cmd = page.locator(".command-bar__input"), logs = page.locator(".command-bar__log-text");
    const canvas = page.locator(".viewport3d canvas").first();
    await cmd.waitFor({timeout:bootTimeout});
    await canvas.waitFor({timeout:bootTimeout});
    const chip = page.getByTestId("viewport-physical-edge-selection");
    const owner = page.locator(".vp-hud--top-right .vp-chip").filter({hasText:"Box"});
    const face = page.locator(".vp-chip").filter({hasText:"Sub-object · Face"});
    const command = async (text, result) => {
      await cmd.fill(text); await cmd.press("Enter");
      await logs.last().filter({hasText: result}).waitFor().catch(async error => {
        throw Error(text + ": " + error.message + "\nRecent logs: " + (await logs.allTextContents()).slice(-6).join(" | ") +
          "\nPage errors: " + errors.join(" | "));
      });
    };
    const marks = async count => {
      if (count) await chip.filter({hasText:new RegExp("^Edges selected: " + count + "$")}).waitFor();
      else await chip.waitFor({state:"hidden"});
    };
    const fit = async () => {
      await command("Top","Viewport: Top");
      await command("ZoomExtents","fitting all objects");
    };
    async function save() {
      const [download] = await Promise.all([page.waitForEvent("download"),
        page.getByRole("button",{name:"Save",exact:true}).first().click()]);
      const parts=[]; for await (const part of await download.createReadStream()) parts.push(part);
      return JSON.parse(Buffer.concat(parts).toString("utf8"));
    }
    async function drag(x0, y0, x1, y1, component = true, cancel = false) {
      const area = await canvas.boundingBox();
      assert(area && area.width > 200 && area.height > 200, "Expected a usable viewport.");
      if (component) { await page.keyboard.down("Control"); await page.keyboard.down("Shift"); }
      await page.mouse.move(area.x + x0 * area.width, area.y + y0 * area.height);
      await page.mouse.down();
      await page.mouse.move(area.x + x1 * area.width, area.y + y1 * area.height, {steps:8});
      if (cancel) await page.keyboard.press("Escape");
      await page.mouse.up();
      if (component) { await page.keyboard.up("Shift"); await page.keyboard.up("Control"); }
    }
    if (flow !== "box") {
      await command("Rectangle Width=10 Height=10 Center=0,0,0", "Created Rectangle curve");
      await command("ExtrudeCrv Height=5 Solid=" + (flow === "solid" ? "Yes" : "No"), "Created ExtrudeCrv");
      const extruded = await save();
      assert.equal(extruded.meshes.length,1);
      assert.equal(extruded.meshes[0].indices.length,flow === "solid" ? 48 : 24);
      if (flow === "cap") {
        await command("SelLast","1 object(s) selected");
        await command("Cap","closed two matching axis-plane ends");
        assert.equal((await save()).meshes[0].indices.length,36);
      }
      await fit();
      await command("SelNone","selection cleared");
      const before = await save();
      await drag(.1,.06,.9,.94);
      await marks(12);
      await command("Delete","nothing selected");
      const after = await save();
      assert.deepEqual(after.meshes,before.meshes);
      assert.deepEqual(after.curves,before.curves);
      assert.deepEqual(errors,[]); assert.deepEqual(offsite,[]);
      console.log("PASS " + flow + ": actual extrusion/12 physical edges, no diagonals/spokes or owner edit.");
      return;
    }
    await command("Box Width=10 Depth=10 Height=5 Center=0,0,0","Created Box");
    await fit();
    await command("SelectionFilterEdges","restricted to EDGES");
    await command("SelNone","selection cleared");
    const original = (await save()).meshes;
    await drag(.1,.44,.9,.56); await marks(0);
    await drag(.9,.44,.1,.56); await marks(4);
    assert.equal(await owner.count(),0);
    await drag(.9,.44,.1,.56); await marks(4);
    await drag(.1,.06,.9,.94); await marks(12);
    await command("Delete","nothing selected");
    assert.deepEqual((await save()).meshes,original);
    await page.keyboard.press("Escape"); await marks(0);
    await drag(.9,.44,.1,.56,true,true); await marks(0);
    await command("SelectionFilter","SelectionFilter dock closed");
    await drag(.1,.06,.9,.94); await marks(12);
    await page.getByRole("button",{name:"Open Layers",exact:true}).click();
    const layerButton = async name => page.getByRole("button",{name:name+" layer Default",exact:true}).click();
    await layerButton("Lock"); await marks(0); await drag(.9,.06,.1,.94); await marks(0);
    await layerButton("Unlock"); await drag(.1,.06,.9,.94); await marks(12);
    await layerButton("Hide"); await marks(0); await drag(.9,.06,.1,.94); await marks(0);
    await layerButton("Show");
    await drag(.1,.06,.9,.94,false); await owner.waitFor();
    await command("Lock","locked"); await drag(.9,.06,.1,.94); await marks(0);
    await command("Unlock","unlocked"); await command("SelAll","selected");
    await command("Hide","hidden"); await drag(.9,.06,.1,.94); await marks(0);
    await command("Show","shown"); await command("SelectionFilterNone","whole objects are picked again");
    await command("SelectionFilter Off","SelectionFilter: OFF");
    const area = await canvas.boundingBox();
    await canvas.click({position:{x:area.width*.39,y:area.height*.4},modifiers:["Control","Shift"]});
    await face.waitFor();
    assert.equal(await owner.count(),0);
    assert.deepEqual(errors,[]); assert.deepEqual(offsite,[]);
    console.log("PASS Box edges: window/crossing, additive, Cancel, owner safety, ordinary selection and complete layer/object masks.");
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
