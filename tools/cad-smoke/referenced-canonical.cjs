// Serve a build with VITE_CANONICAL_KERNEL=1 VITE_RETAINED_DXF_LINES=1.
// Usage: node tools/cad-smoke/referenced-canonical.cjs PORT [OFF_PORT]
// Optional OFF_PORT checks that a build with both features disabled refuses v8.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { chromium } = require("playwright-core");

const references = [{
  id: "dxfref-floor", name: "Floor.dxf", reference: {
    schema: "tomo.dxf-line-reference/1", unit: "m", includeLayers: null,
    layers: [{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
    definitions: [{name:"Grid",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,4,1],closed:false}],children:[]}],
    placements:[{sourceOrdinal:2,definition:0,layer:0,affine:[1,0,0,1,40000,50000,1,0]}],
  },
}];

(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH,
    args:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    async function create(port) {
      assert.ok(Number.isInteger(port) && port>0 && port<65536,"valid local HTTP port required");
      const base="http://127.0.0.1:"+port, errors=[];
      const p=await browser.newPage({viewport:{width:1366,height:760},acceptDownloads:true});
      p.setDefaultTimeout(45000);
      p.on("pageerror",e=>errors.push(e.message));
      p.on("dialog",d=>d.accept());
      await p.route("**/*",route=>route.request().url().startsWith(base+"/")?route.continue():route.abort());
      await p.addInitScript(() => {
        const scenes=[];
        window.__THREE_DEVTOOLS__=new EventTarget();
        window.__THREE_DEVTOOLS__.addEventListener("observe",e=>{
          if(e.detail.isScene) scenes.push(e.detail);
        });
        window.getDxfSibling=()=>scenes.flatMap(s=>s.children).find(g=>
          g.visible && g.children.length && g.children.every(o=>o.isLineSegments && o.geometry.isInstancedBufferGeometry));
      });
      await p.goto(base+"/",{waitUntil:"domcontentloaded"});
      const cmd=p.locator(".command-bar__input");
      const log=p.locator(".command-bar__log-text");
      await cmd.waitFor();
      await p.locator(".viewport3d canvas").first().waitFor();
      async function run(text) {
        await cmd.fill(text);
        await cmd.press("Enter");
      }
      async function save() {
        const download=p.waitForEvent("download");
        await run("Save File=proof.tomo3d.json");
        return JSON.parse(fs.readFileSync(await (await download).path(),"utf8"));
      }
      async function open(d,result) {
        await p.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
          name:"probe.tomo3d.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(d)),
        });
        await log.filter({hasText:result}).last().waitFor();
      }
      return {p,run,save,open,log,errors};
    }
    const {p,run,save,open,log,errors}=await create(Number(process.argv[2]));
    const empty=await save();
    await open({...empty,name:"Retained",schemaVersion:6,cadLineReferences:references},/Opened project.*Retained/);
    const dxf=await save();
    const ready=p.getByRole("status").filter({hasText:/^Read-only CAD reference$/});
    await ready.waitFor();
    await p.waitForFunction(()=>!!window.getDxfSibling());
    await p.evaluate(()=>{
      const live=window.savedDxfSibling=window.getDxfSibling();
      window.dxfDisposals=0;
      for(const line of live.children) line.geometry.addEventListener("dispose",()=>window.dxfDisposals++);
    });
    assert.equal(dxf.schemaVersion,6);
    assert.deepEqual(dxf.cadLineReferences,references);
    await run("ExactBox 4 0.25 3 Origin=40000,50000,0 Yaw=0");
    await log.filter({hasText:/Rust B-Rep · 3 m³/}).last().waitFor();
    const mixed=await save();
    assert.equal(mixed.schemaVersion,8);
    assert.equal(mixed.app,"TOMO3D");
    assert.equal(mixed.canonicalBodies.length,1);
    await ready.waitFor();
    const preview=p.locator('[data-exact-preview="ready"]');
    await run("SelAll");
    for (let i=0;i<8;i++) {
      await run("ExactMove 0 0 1 Preview");
      await preview.waitFor();
      await p.keyboard.press("Escape");
      await preview.waitFor({state:"detached"});
    }
    assert.deepEqual(await p.evaluate(()=>[window.getDxfSibling()===window.savedDxfSibling,window.dxfDisposals]),[true,0]);
    console.log("PASS eight WASM previews: same CAD sibling, zero CAD GPU disposals");
    await run("ZoomExtents");
    assert.deepEqual(mixed.cadLineReferences,references);
    assert.equal(mixed.meshes.length,1);
    // SelAll itself has a history step. The preview/cancel loops must not
    // add another one between that step and creation of the exact wall.
    await run("Undo");
    assert.deepEqual((await save()).canonicalBodies,mixed.canonicalBodies);
    await run("Undo");
    assert.equal((await save()).schemaVersion,6);
    await run("Redo");
    assert.deepEqual((await save()).canonicalBodies,mixed.canonicalBodies);
    const withOutdatedCache=structuredClone(mixed);
    withOutdatedCache.name="Mixed";
    withOutdatedCache.meshes[0].positions[0][0]+=100;
    await open(withOutdatedCache,/Opened project.*Mixed/);
    await run("Volume");
    await log.filter({hasText:/Volume total: 3 m³/}).last().waitFor();
    const reopened=await save();
    assert.deepEqual(reopened.canonicalBodies,mixed.canonicalBodies);
    assert.deepEqual(reopened.cadLineReferences,mixed.cadLineReferences);
    assert.deepEqual(reopened.meshes,mixed.meshes);
    const badDxf=structuredClone(mixed);
    badDxf.cadLineReferences[0].reference.placements[0].definition=10;
    await open(badDxf,/Invalid retained CAD index/);
    const badBody=structuredClone(mixed);
    badBody.canonicalBodies[0].vertices[0].point[0]="invalid";
    await open(badBody,/Open: Rust B-Rep:/);
    const preserved=await save();
    assert.deepEqual(preserved.canonicalBodies,mixed.canonicalBodies);
    assert.deepEqual(preserved.cadLineReferences,mixed.cadLineReferences);
    assert.deepEqual(preserved.meshes,mixed.meshes);
    assert.deepEqual(errors,[]);
    await p.close();
    if(process.argv[3]) {
      const off=await create(Number(process.argv[3]));
      const before=await off.save();
      await off.open(mixed,/cannot display retained DXF references/);
      const after=await off.save();
      assert.equal(after.schemaVersion,before.schemaVersion);
      assert.deepEqual(after.meshes,before.meshes);
      assert.deepEqual(off.errors,[]);
      await off.p.close();
    }
    console.log("PASS retained v6 to combined v8, real WASM read, undo/redo, reopen, both corrupt authorities rejected");
  } finally {
    await browser.close();
  }
})().catch(e=>{console.error(e);process.exitCode=1;});
