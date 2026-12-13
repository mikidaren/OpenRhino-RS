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
