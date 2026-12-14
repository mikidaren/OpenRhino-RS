// Generated in memory, using the same Three.js rhino3dm WASM as the importer.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");

function box(v, f, x, y, z, w, t, h) {
  const i = v.count;
  for (const dz of [0,h]) for (const [dx,dy] of [[0,0],[w,0],[w,t],[0,t]]) v.add(x+dx,y+dy,z+dz);
  for (const [a,b,c,d] of [[3,2,1,0],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]])
    f.addQuadFace(i+a,i+b,i+c,i+d);
}

async function facade() {
  const lib = path.resolve(__dirname, "../../apps/desktop/node_modules/three/examples/jsm/libs/rhino3dm");
  // The vendored UMD needs a CommonJS extension outside Three's ESM package.
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "tomo-dense-"));
  try {
    const loader = path.join(tmp, "loader.cjs");
    fs.copyFileSync(path.join(lib, "rhino3dm.js"), loader);
    const m = await require(loader)({wasmBinary:fs.readFileSync(path.join(lib, "rhino3dm.wasm"))});
    const doc = new m.File3dm(), layer = new m.Layer();
    layer.name = "Sunshade";
    doc.layers().add(layer);
    layer.delete();
    doc.settings().modelUnitSystem = m.UnitSystem.Meters;
    const objects = doc.objects();
    for (let r = 0; r < 28; r++) for (let c = 0; c < 36; c++) {
      const x = (c-18)*2.4, z = r*3.3;
      const mesh = new m.Mesh(), v = mesh.vertices(), f = mesh.faces();
      for (const dx of [0,2.3]) box(v,f,x+dx,0,z,0.08,0.16,3.28);
      for (const dz of [0,3.2]) box(v,f,x+.08,0,z+dz,2.22,.16,.08);
      for (let i=0; i<6; i++) box(v,f,x+.08,-.25,z+.38+i*.5,2.22,.25,.055);
      assert(mesh.isValid && v.count === 80 && f.count === 60);
      const attr = new m.ObjectAttributes();
      attr.layerIndex = 0;
      attr.name = "sunshade-"+r+"-"+c;
      objects.addMesh(mesh, attr);
      v.delete(); f.delete(); attr.delete(); mesh.delete();
    }
    assert.equal(objects.count, 1008);
    const buffer = Buffer.from(doc.toByteArray());
    objects.delete(); doc.delete();
    return buffer;
  } finally { fs.rmSync(tmp, {recursive:true, force:true}); }
}

function observe() {
  const frames = window.denseFrames = [];
  localStorage.setItem("tomo3d.graphics.quality.v1", JSON.stringify({volumetricClouds:false}));
  let frame;
  const raf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = fn => raf(time => {
    frame = {draws:0, lines:0, faces:0};
    const start = performance.now();
    try { return fn(time); }
    finally {
      frame.ms = +(performance.now() - start).toFixed(2);
      if (frame.draws) frames.push(frame);
      if (frames.length > 60) frames.shift();
      frame = null;
    }
  });
  // Each bay submits 120 triangles and 180 edge segments. Count GL submissions,
  // not internal Three.js data structures or the number of document objects.
  const gl = WebGL2RenderingContext.prototype;
  const offscreen = new WeakMap(), bind = gl.bindFramebuffer;
  gl.bindFramebuffer = function(target, fb) {
    if (target === this.FRAMEBUFFER || target === this.DRAW_FRAMEBUFFER) offscreen.set(this, !!fb);
    return bind.call(this, target, fb);
  };
  for (const name of ["drawElements", "drawArrays", "drawElementsInstanced", "drawArraysInstanced"]) {
    const raw = gl[name], slot = name.startsWith("drawElements") ? 1 : 2;
    gl[name] = function(...args) {
      if (frame) {
        frame.draws++;
        if (!offscreen.get(this) && args[slot] === 360) {
          if (args[0] === this.LINES) frame.lines++;
          if (args[0] === this.TRIANGLES) frame.faces++;
        }
      }
      return raw.apply(this,args);
    };
  }
}

async function dense(page, url, command) {
  const buffer = await facade();
  await page.addInitScript(observe);
  await page.goto(url);
  await page.locator(".command-bar__input").waitFor();
  page.once("dialog", async dialog => {
    if (dialog.type() === "confirm" && /Rhino 3DM/.test(dialog.message()) && /Mesh: 1008 /.test(dialog.message())) await dialog.accept();
    else await dialog.dismiss();
  });
  const start = Date.now();
  await page.locator('input[accept*=".3dm"]').first().setInputFiles({name:"facade.3dm", mimeType:"application/octet-stream", buffer});
  const log = page.locator(".command-bar__log-text");
  await log.filter({hasText:"Native 3DM: added 1008 mesh"}).first().waitFor();
  console.log("  file picker to import log (ms)", Date.now()-start);
  await command(page,"Perspective; ZoomExtents; SelNone");
  await page.waitForFunction(() => denseFrames.at(-1)?.lines === 1008);
  const canvas = await page.locator(".viewport3d canvas").first().boundingBox();
  const x = canvas.x + canvas.width*.75, y = canvas.y + canvas.height*.58;
  const reference = process.env.CAD_DENSE_REFERENCE === "1";
  async function orbit(scenario, lines) {
    await page.mouse.move(x,y);
    await page.mouse.down({button:"right"});
    try {
      const samples = [];
      for (let i=1; i<=8; i++) {
        await page.mouse.move(x+6*i,y+i);
        await page.evaluate(() => { denseFrames.length = 0; });
        await page.waitForFunction(() => denseFrames.length >= 1);
        const frame = await page.evaluate(() => denseFrames[0]);
        if (i > 2) samples.push(frame);
      }
      const median = key => samples.map(f => f[key]).sort((a,b) => a-b)[Math.floor(samples.length/2)];
      const summary = Object.fromEntries(["draws","faces","lines","ms"].map(k => [k,median(k)]));
      console.log("  orbit", scenario, summary);
      assert.equal(summary.lines, reference ? 1008 : lines);
      assert.equal(summary.faces, 1008);
    } finally { await page.mouse.up({button:"right"}); }
    await page.evaluate(() => { denseFrames.length = 0; });
    await page.waitForFunction(() => denseFrames.at(-1)?.lines === 1008);
    console.log("  released",scenario,await page.evaluate(() => denseFrames.at(-1)));
  }
  await orbit("plain",0);
  await command(page,"Perspective; ZoomExtents; SelName Name=sunshade-14-18");
  await log.filter({hasText:/1 object.*selected/}).first().waitFor();
  await orbit("selected",1);
  await command(page,"What");
  await log.filter({hasText:/What sunshade-14-18/}).first().waitFor();
}

module.exports = dense;
