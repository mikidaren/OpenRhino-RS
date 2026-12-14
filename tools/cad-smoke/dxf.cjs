const assert = require("node:assert/strict");

// A 6 × 4 m grid, raised column and Chinese label. The last layer must be
// explicitly excluded in the picker, not removed from the input fixture.
function gridDxf() {
  const line = (x,y,u,v) => [0,"LINE",8,"AXES",10,x,20,y,11,u,21,v];
  return [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...line(0,0,6000,0), ...line(0,4000,6000,4000),
    ...line(0,0,0,4000), ...line(6000,0,6000,4000),
    0,"CIRCLE",8,"COLUMN",10,3000,20,2000,30,450,40,300,
    0,"TEXT",8,"标注",10,3500,20,2000,30,450,40,250,1,"中柱 A1",
    0,"LINE",8,"OMIT",10,10,20,10,11,90,21,90,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
}

function checkGrid(doc, before) {
  assert.deepEqual(doc.curves.slice(0,before.curves.length),before.curves);
  assert.equal(doc.curves.length,before.curves.length + 5);
  assert(!doc.layers.some(l => l.name === "OMIT"));
  for (const name of ["AXES","COLUMN","标注"]) assert(doc.layers.some(l => l.name === name));
  const axes = doc.curves.filter(c => c.layer === "AXES");
  assert.deepEqual(axes.map(c => c.points.map(p => [p.x,p.y,p.z])), [
    [[0,0,0],[6,0,0]], [[0,4,0],[6,4,0]], [[0,0,0],[0,4,0]], [[6,0,0],[6,4,0]],
  ]);
  const ring = doc.curves.find(c => c.layer === "COLUMN");
  assert(ring?.kind === "Circle" && ring.closed && ring.points.length >= 4);
  for (const p of ring.points) {
    assert.equal(p.z,0.45);
    assert(Math.abs(Math.hypot(p.x-3,p.y-2)-0.3) < 1e-10);
  }
  const labels = doc.annotations.filter(a => a.layer === "标注");
  assert.equal(labels.length,1);
  const [label] = labels;
  assert.equal(label.kind,"text");
  assert.equal(label.value,"中柱 A1");
  assert.equal(label.height,0.25);
  assert.deepEqual(label.insertion,{x:3.5,y:2,z:0.45});
}

module.exports = { gridDxf, checkGrid };

// A mixed model/sheet drawing at 40 km. Never use a user drawing here.
async function survey(page, url, command, save, importProject) {
  const buffer = Buffer.from([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    ...["BUILD","NOTES","FROZEN","BLANK","PAPER"].flatMap(l=>[0,"LAYER",2,l,70,l==="FROZEN"?1:0,62,3]),
    0,"ENDTAB",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LINE",8,"BUILD",10,40000,20,50000,30,2,11,40006,21,50000,31,2,
    0,"3DFACE",8,"BUILD",10,40000,20,50000,30,2,11,40006,21,50000,31,2,12,40006,22,50004,32,2,13,40000,23,50004,33,2,
    0,"TEXT",8,"NOTES",10,40003,20,50002,30,2,40,0.2,1,"LEVEL",
    0,"LINE",8,"FROZEN",10,40003,20,50001,30,2,11,40004,21,50002,31,2,
    0,"LINE",67,1,8,"PAPER",10,0,20,0,11,841,21,594,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  await importProject(page, url, require("./fixtures.cjs").loftFixture());
  const before = await save(page);
  const keys = ["curves","meshes","annotations","layers"];
  const picker = page.getByRole("dialog", {name:"Import CAD Layers"});
  for (const name of ["Cancel","Import CAD"]) {
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), command(page,"ImportCAD")]);
    await chooser.setFiles({name:"survey.dxf",mimeType:"application/dxf",buffer});
    await picker.getByText("2 / 5 layers selected").waitFor();
    await picker.getByRole("button",{name,exact:true}).click();
    await picker.waitFor({state:"hidden"});
    if (name === "Cancel") {
      const cancelled = await save(page);
      for (const key of keys) assert.deepEqual(cancelled[key],before[key],"Cancel " + key);
    }
  }
  const saved = await save(page);
  assert.deepEqual(saved.layers.slice(before.layers.length).map(l=>l.name),["BUILD","NOTES"]);
  assert.deepEqual(saved.curves.at(-1).points,[{x:40000,y:50000,z:2},{x:40006,y:50000,z:2}]);
  assert.deepEqual(saved.meshes.at(-1).positions[0],[40000,50000,2]);
  assert.deepEqual(saved.annotations.at(-1).insertion,{x:40003,y:50002,z:2});
  await command(page,"SelNone");
  await command(page,"SelLast");
  await page.locator(".command-bar__log-text").filter({hasText:"SelLast: 2 object(s) selected"}).first().waitFor();
  await command(page,"Delete");
  const remaining = await save(page);
  for (const key of ["curves","meshes"]) assert.deepEqual(remaining[key],before[key],"Delete " + key);
  await importProject(page,url,saved);
  const reopened = await save(page);
  for (const key of keys) assert.deepEqual(reopened[key],saved[key],"Reopen " + key);
}
module.exports.survey = survey;
