const assert = require("node:assert/strict");

// Both drawings are 2D XY, in mm. The height comes from a known section segment.
function drawing(section) {
  const rect = (layer,x,y,w,h) => [0,"LWPOLYLINE",8,layer,90,4,70,1,
    10,x,20,y,10,x+w,20,y,10,x+w,20,y+h,10,x,20,y+h];
  const line = (layer,x,h) => [0,"LINE",8,layer,10,x,20,0,11,x,21,h];
  const entities = section
    ? [...line("STOREY",-500,3300), ...line("D1_HEIGHT",2200,2100), ...rect("COLUMN",5400,0,400,3300)]
    : [...line("AXIS",0,4000), ...line("AXIS",6000,4000), ...rect("SLAB",0,0,6000,4000),
       ...rect("COLUMN",5400,3400,400,400)];
  return Buffer.from([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...entities,0,"ENDSEC",0,"EOF",""].join("\n"));
}

function checkSlab({indices,positions}) {
  assert.equal(indices.length, 16*3);
  let volume6 = 0;
  const incidence = new Map();
  for (let i=0; i<indices.length; i+=3) {
    const [a,b,c] = indices.slice(i,i+3).map(j => positions[j]);
    const [x,y,z] = b.map((v,k) => v-a[k]);
    const [u,v,w] = c.map((n,k) => n-a[k]);
    const normal = [y*w-z*v, z*u-x*w, x*v-y*u];
    assert(Math.hypot(...normal)>0, "Degenerate slab triangle");
    volume6 += normal.reduce((sum,n,k) => sum+n*a[k],0);
    for (const [p,q] of [[a,b],[b,c],[c,a]]) {
      const from = p.join(","), to = q.join(",");
      const key = [from,to].sort().join("|");
      incidence.set(key,[...(incidence.get(key) ?? []), from<to ? 1 : -1]);
    }
  }
  for (const pair of incidence.values()) assert.deepEqual(pair.sort(),[-1,1]);
  assert(Math.abs(volume6/6-3.6)<1e-9, "Expected 3.6 m³ signed volume");
}

module.exports = async function drawingFlow(page,url,command,save,importProject) {
  await page.route("**/*", route => new URL(route.request().url()).origin === new URL(url).origin
    ? route.continue() : route.abort());
  async function step(text,result) {
    // Only the latest command/result pair may be visible, including repeated errors.
    await command(page,text);
    await page.waitForFunction(([input,expected]) => {
      const rows = [...document.querySelectorAll(".command-bar__log-text")].map(e=>e.textContent);
      return rows.at(-2)===input && rows.at(-1).includes(expected);
    }, [text,result]);
  }
  for (const first of [false,true]) {
    await page.goto(url);
    await page.locator(".viewport3d canvas").first().waitFor();
    for (const section of [first,!first]) {
      const [picker] = await Promise.all([page.waitForEvent("filechooser"),command(page,"ImportCAD")]);
      await picker.setFiles({name:section?"section.dxf":"plan.dxf", mimeType:"application/dxf", buffer:drawing(section)});
      const modal = page.getByRole("dialog",{name:"Import CAD Layers"});
      await modal.getByRole("button",{name:"Import CAD",exact:true}).click();
      await modal.waitFor({state:"hidden"});
    }
    const before = await save(page);
    assert.equal(before.curves.length,7);
    await step("SelLayer Layer=STOREY","storey: 1 object");
    await step("What","[STOREY]: Line curve · 2 points · open · length 3.3 m");
    await step("SelLayer Layer=COLUMN","column: 2 object");
    for (const cmd of ["ExtrudeCrv Height=3300mm","ExtrudeCrv"]) await step(cmd,"2 curves selected. Select one");
    const refused = await save(page);
    assert.deepEqual(refused.curves,before.curves);
    assert.deepEqual(refused.meshes,[]);
    await step("Undo","reverted the last change");
    await step("What","[STOREY]: Line curve · 2 points · open · length 3.3 m");
    console.log("  both extrusions refused; selection undo intact:",first?"section first":"plan first");
    if (!first) continue;
    await step("SelLayer Layer=SLAB","slab: 1 object");
    await step("ExtrudeCrv Height=-150mm","Created ExtrudeCrv");
    const saved = await save(page);
    assert.equal(saved.meshes.length,1);
    assert.deepEqual(saved.curves,before.curves);
    checkSlab(saved.meshes[0]);
    await importProject(page,url,saved);
    const reopened = await save(page);
    for (const key of ["curves","meshes","layers"]) assert.deepEqual(reopened[key],saved[key]);
    console.log("  slab: 16 nondegenerate triangles, 3.6 m³; reopen identical");
  }
};
