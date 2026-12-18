// Serve a dev app with VITE_CANONICAL_KERNEL=1 VITE_RETAINED_DXF_LINES=1.
// Usage: node tools/cad-smoke/referenced-canonical.cjs PORT [DEFAULT_PORT]
// Optional DEFAULT_PORT checks that a stock production build opens the issued v8 archive.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { chromium } = require("playwright-core");

const { basename, join } = require("node:path");

// Synthetic, block-only survey sample. Declares mm; two occurrences of
// the same 6 x 4 m grid have different world coordinates and elevations.
const fixture=join(__dirname,"fixtures","referenced-grid-mm.dxf");
function checkDxf(project) {
  assert.equal(project.schemaVersion,6);
  assert.deepEqual(project.meshes,[]);
  assert.deepEqual(project.curves,[]);
  assert.equal(project.cadLineReferences.length,1);
  const [{id,name,reference}]=project.cadLineReferences;
  assert.match(id,/^dxfref-/);
  assert.equal(name,basename(fixture));
  assert.equal(reference.unit,"m");
  assert.equal(reference.includeLayers,null);
  assert.deepEqual(reference.layers.map(l=>l.name),["0","AXES"]);
  assert.equal(reference.definitions.length,1);
  assert.equal(reference.definitions[0].name,"Grid");
  assert.deepEqual(reference.definitions[0].strokes.map(s=>s.xy),[
    [0,0,6,0],[6,0,6,4],[6,4,0,4],[0,4,0,0],
  ]);
  assert.deepEqual(reference.placements.map(p=>[p.sourceOrdinal,p.definition,p.affine]),[
    [0,0,[1,0,0,1,40000,50000,1,.45]],
    [1,0,[1,0,0,1,40020,50005,1,6.8]],
  ]);
}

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
    const chooser=p.waitForEvent("filechooser");
    await run("ImportCAD");
    await (await chooser).setFiles(fixture);
    const picker=p.getByRole("dialog",{name:"Import CAD Layers"});
    const readOnly=picker.getByRole("checkbox",{name:/Import blocks as read-only references/});
    await readOnly.waitFor();
    assert.equal(await readOnly.isChecked(),false);
    const units=picker.getByRole("combobox",{name:"Unit Scale"});
    assert.equal(await units.inputValue(),"auto");
    assert.match(await units.locator('option[value="auto"]').textContent(),/Millimeters → m, ×0[.]001/);
    await readOnly.check();
    assert.equal(await picker.getByRole("checkbox",{name:/Move geometry to origin/}).isDisabled(),true);
    await picker.getByRole("button",{name:"Import CAD",exact:true}).click();
    await picker.waitFor({state:"hidden"});
    await log.filter({hasText:/retained 2 read-only block placements at source coordinates/}).last().waitFor();
    const dxf=await save();
    checkDxf(dxf);
    const references=dxf.cadLineReferences;
    console.log("PASS actual DXF chooser: mm to m, 40/50 km XY retained, two elevations, no editable copies");
    const ready=p.getByRole("status").filter({hasText:/^Read-only CAD reference$/});
    await ready.waitFor();
    await p.waitForFunction(()=>!!window.getDxfSibling());
    await p.evaluate(()=>{
      const live=window.savedDxfSibling=window.getDxfSibling();
      window.dxfDisposals=0;
      for(const line of live.children) line.geometry.addEventListener("dispose",()=>window.dxfDisposals++);
    });
    await run("ExactBox 4 0.25 3 Origin=40000,50000,0.45 Yaw=0");
    await log.filter({hasText:/Rust B-Rep · 3 m³/}).last().waitFor();
    const mixed=await save();
    assert.equal(mixed.schemaVersion,8);
    assert.equal(mixed.app,"TOMO3D");
    assert.equal(mixed.canonicalBodies.length,1);
    assert.deepEqual(mixed.canonicalBodies[0].placement.origin,{x:40000,y:50000,z:.45});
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
    const wallUndone=await save();
    checkDxf(wallUndone);
    assert.deepEqual(wallUndone.cadLineReferences,references);
    await run("Undo");
    const importUndone=await save();
    assert.equal(importUndone.schemaVersion,2);
    assert.equal(importUndone.cadLineReferences,undefined);
    assert.deepEqual(importUndone.meshes,[]);
    await run("Redo");
    assert.deepEqual((await save()).cadLineReferences,references);
    await run("Redo");
    assert.deepEqual((await save()).canonicalBodies,mixed.canonicalBodies);
    const withOutdatedCache=structuredClone(mixed);
    withOutdatedCache.name="Mixed";
    withOutdatedCache.meshes[0].positions[0][0]+=100;
    await open(withOutdatedCache,/Opened project.*Mixed/);
    await ready.waitFor();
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
      const stock=await create(Number(process.argv[3]));
      await stock.open(mixed,/Opened project/);
      await stock.p.getByRole("status").filter({hasText:/^Read-only CAD reference$/}).waitFor();
      await stock.p.waitForFunction(()=>!!window.getDxfSibling());
      const after=await stock.save();
      assert.equal(after.schemaVersion,8);
      assert.deepEqual(after.cadLineReferences,mixed.cadLineReferences);
      assert.deepEqual(after.canonicalBodies,mixed.canonicalBodies);
      assert.deepEqual(after.meshes,mixed.meshes);
      assert.deepEqual(stock.errors,[]);
      await stock.p.close();
    }
    console.log("PASS DXF import to v6 and v8, real WASM read, undo/redo of import and wall, reopen, both corrupt authorities rejected");
  } finally {
    await browser.close();
  }
})().catch(e=>{console.error(e);process.exitCode=1;});
