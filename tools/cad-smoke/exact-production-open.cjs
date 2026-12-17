// Shipping-style Vite build smoke; serve both immutable dist directories on
// loopback at /OpenRhino-RS/ with normal JS and WASM MIME types.
// Usage: node tools/cad-smoke/exact-production-open.cjs ENABLED_PORT DEFAULT_PORT
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { readFile } = require("node:fs/promises");
const { join } = require("node:path");
const { chromium } = require("playwright-core");

const platform = process.platform === "win32" ? ".exe" : "";
const cli = join(__dirname, "../kernel-smoke/target/release/kernel-smoke" + platform);
const native = JSON.parse(execFileSync(cli, ["--body"], {encoding:"utf8",input:JSON.stringify({
  protocolVersion:1, unit:"m", op:"createBox", shellId:"shipping-gate-exact", dims:[4,3,2],
})}));
assert.equal(native.ok,true);
assert.equal(native.localTopology.volume,24);
const exactId = native.body.shell.id;

function httpOrigin(arg) {
  const port=Number(arg);
  assert.ok(Number.isInteger(port) && port>0 && port<65536, "valid loopback port required");
  return "http://127.0.0.1:"+port;
}

async function probe(browser, origin, outcome, schemaVersion=9) {
  const base=origin+"/OpenRhino-RS/";
  const context=await browser.newContext({viewport:{width:1366,height:760},acceptDownloads:true});
  const page=await context.newPage();
  page.setDefaultTimeout(45_000);
  const workers=[], wasm=[], errors=[], replacementPrompts=[];
  page.on("pageerror",e=>errors.push(e.message));
  page.on("dialog",async dialog=>{
    if (dialog.type()==="confirm" && /^Replace the current project\? Any unsaved changes will be lost\.$/.test(dialog.message())) {
      replacementPrompts.push(dialog.message());
      await dialog.accept();
    } else {
      errors.push("Unexpected dialog: "+dialog.message());
      await dialog.dismiss();
    }
  });
  page.on("worker",w=>workers.push(w.url()));
  const isKernelAsset=url=>/\/prism_bg(?:-[^/]+)?\.wasm$/.test(url.pathname);
  page.on("request",request=>{
    const url=new URL(request.url());
    if (isKernelAsset(url)) wasm.push(url.href);
  });
  // Do not intercept ordinary same-origin asset traffic. Routing every
  // request can itself delay a cold Worker beyond its real request budget.
  await context.route(url=>url.origin!==origin,route=>route.abort());
  if (outcome==="blocked") await context.route(isKernelAsset,route=>route.abort());
  const command=page.locator(".command-bar__input");
  const log=text=>page.locator(".command-bar__log-text").filter({hasText:text}).last();
  const run=async value=>{await command.fill(value);await command.press("Enter");};
  const save=async()=>{
    const downloaded=page.waitForEvent("download");
    await run("Save File=production-wasm-gate.tomo3d.json");
    return JSON.parse(await readFile(await (await downloaded).path(),"utf8"));
  };
  const open=async input=>page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
    name:"production-wasm-gate.tomo3d.json",mimeType:"application/json",
    buffer:Buffer.from(JSON.stringify(input)),
  });
  try {
    await page.goto(base, {waitUntil:"networkidle"});
    await command.waitFor();
    await page.locator(".viewport3d canvas").first().waitFor();
    await run("ExactBox 4 3 2");
    await log(/kernelUnavailable/).waitFor();
    await run("Box Width=4 Depth=3 Height=2 Center=20,0,0");
    await log(/^Created Box on layer /).waitFor();
    const before=await save();
    assert.equal(before.schemaVersion,2,"ordinary typed Box must remain ordinary");
    assert.equal(before.canonicalBodies,undefined);
    assert.equal(before.meshes.length,1);
    assert.deepEqual(wasm,[],"startup, rejected ExactBox, ordinary Box and Save must not load WASM");
    assert.deepEqual(workers.filter(url=>url.includes("canonical.worker")),[],
      "startup must not create the canonical Worker");

    // v9 exact owner comes from native Rust. The deliberately displaced render
    // positions show that the project cannot treat its cache as authority.
    const [ordinary]=before.meshes;
    const exactMesh={...native.localMesh,layer:ordinary.layer,canonicalDisplayOwner:exactId,
      positions:native.localMesh.positions.map(([x,y,z])=>[x+100,y,z])};
    const fixture={...before,name:"Production WASM gate",schemaVersion,canonicalBodies:[native.body],
      ...(schemaVersion===9
        ? {meshes:[ordinary,exactMesh],canonicalDisplayIds:[exactId]}
        : {meshes:[{...exactMesh,canonicalDisplayOwner:undefined}],archPropsMap:{}}),
    };
    await open(fixture);
    if (outcome==="open") {
      const opening=log(/Opened project .*Production WASM gate|^Open: /);
      await opening.waitFor();
      assert.match(await opening.textContent(),/Opened project .*Production WASM gate/);
      const roundTrip=await save();
      assert.equal(roundTrip.schemaVersion,schemaVersion);
      assert.deepEqual(roundTrip.canonicalBodies,[native.body]);
      if (schemaVersion===9) {
        assert.deepEqual(roundTrip.canonicalDisplayIds,[exactId]);
        assert.deepEqual(roundTrip.meshes.find(m=>m.id===ordinary.id),ordinary);
      } else {
        assert.equal(roundTrip.canonicalDisplayIds,undefined);
        assert.equal(roundTrip.meshes.length,1);
      }
      const rebuilt=roundTrip.meshes.find(m=>m.id===exactId);
      assert.equal(rebuilt.canonicalDisplayOwner,schemaVersion===9 ? exactId : undefined);
      assert.deepEqual(rebuilt.positions,native.localMesh.positions);
      assert.deepEqual(rebuilt.indices,native.localMesh.indices);
    } else {
      await log(outcome==="blocked"
        ? /Open: .*kernelUnavailable/
        : /Open: Enable the canonical B-Rep kernel to open schema 9/).waitFor();
      const after=await save();
      delete before.savedAt;
      delete after.savedAt;
      assert.deepEqual(after,before,"failed exact open must leave the ordinary project intact");
    }
    const expected=outcome==="disabled"?0:1;
    assert.equal(wasm.length,expected,"the exact open must own all WASM loading");
    const canonicalWorkers=workers.filter(url=>url.includes("canonical.worker"));
    assert.equal(canonicalWorkers.length,expected);
    assert.equal(replacementPrompts.length,outcome==="open"?1:0,
      "only a fully validated open can request replacement");
    assert.deepEqual(errors,[],"no unhandled page errors or unexpected dialogs");
    console.log(`PASS ${outcome} schema ${schemaVersion}: canonical Worker ${canonicalWorkers.length}, WASM request ${wasm.length}`);
  } catch (error) {
    console.error(outcome, "command log:", (await page.locator(".command-bar__log-text").allTextContents()).slice(-8));
    throw error;
  } finally { await context.close(); }
}

(async()=>{
  const enabled=httpOrigin(process.argv[2]),disabled=httpOrigin(process.argv[3]);
  const browser=await chromium.launch({executablePath:process.env.CAD_CHROMIUM||process.env.CHROMIUM_PATH,
    args:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    await probe(browser,enabled,"open");
    await probe(browser,enabled,"open",5);
    await probe(browser,enabled,"blocked");
    await probe(browser,disabled,"disabled");
  } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1;});
