#!/usr/bin/env node
// Standalone browser smoke. Only the three synthetic boxes below are loaded.
// Usage: CAD_CHROMIUM=/path/to/chromium NODE_PATH=/path/to/deps node tools/cad-smoke/quad-viewport-lod.cjs http://127.0.0.1:5173
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");

const origin = new URL(process.argv[2] || "http://127.0.0.1:5173");
assert.equal(origin.protocol, "http:");
assert(["127.0.0.1", "[::1]", "localhost"].includes(origin.hostname)
  && !origin.username && !origin.password, "Use a trusted local TOMO3D server.");

function box(name, center, side, color) {
  const points = [[-1,-1,-1],[1,-1,-1],[1,1,-1],[-1,1,-1],
    [-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]].map(p =>
    p.map((value,i) => value * side / 2 + center[i]));
  const quads = [
    [[0,3,2,1],[0,0,-1]], [[4,5,6,7],[0,0,1]],
    [[0,1,5,4],[0,-1,0]], [[1,2,6,5],[1,0,0]],
    [[2,3,7,6],[0,1,0]], [[3,0,4,7],[-1,0,0]],
  ];
  const positions = [], normals = [], indices = [];
  for (const [corners, normal] of quads) {
    const start = positions.length;
    positions.push(...corners.map(i => points[i]));
    normals.push(normal,normal,normal,normal);
    indices.push(...[0,1,2,0,2,3].map(i => i + start));
  }
  return { id: name, name, layer:name, color, positions, normals, indices };
}

function scanFrame(canvas, action) {
  return new Promise((resolve,reject) => {
    const captured = new Image();
    captured.onerror = reject;
    captured.onload = () => {
      const bitmap = document.createElement("canvas");
      bitmap.width = captured.width;
      bitmap.height = captured.height;
      const context = bitmap.getContext("2d");
      context.drawImage(captured,0,0);
      const { width, height } = bitmap;
      const ref = window.__tomoQuadSmokePixels;
      const changed = [0,0,0,0];
      const data = context.getImageData(0,0,width,height).data;
      const quads = Array.from({length:4},() => ({green:0,magenta:0,amber:0}));
      for (let i=0;i<data.length;i+=4) {
        const pixel = i >> 2;
        const x=pixel%width, y=(pixel/width)|0;
        const pane=(x >= width/2 ? 1 : 0) + (y >= height/2 ? 2 : 0);
        const q=quads[pane];
        const [r,g,b]=[data[i],data[i+1],data[i+2]];
        if (action==="diff" && ref?.length===data.length &&
          Math.max(Math.abs(ref[i]-r),Math.abs(ref[i+1]-g),Math.abs(ref[i+2]-b))>=13) changed[pane]++;
        if (g>=70 && g-r>=35 && g-b>=35) q.green++;
        if (r>=75 && b>=75 && Math.min(r,b)-g>=40) q.magenta++;
        if (r>=120 && g>=75 && g+45<=r && g-b>=40) q.amber++;
      }
      if (action==="remember") window.__tomoQuadSmokePixels = data;
      resolve(action==="diff"?changed:quads);
    };
    captured.src=canvas.toDataURL("image/png");
  });
}

async function run() {
  const args=["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"];
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,args});
  try {
    const context=await browser.newContext({viewport:{width:1280,height:860},locale:"en-US",deviceScaleFactor:1,serviceWorkers:"block"});
    const external=[], errors=[], glLost=[];
    await context.route("**/*", route => {
      if (new URL(route.request().url()).origin === origin.origin) return route.continue();
      external.push(new URL(route.request().url()).origin);
      return route.abort();
    });
    await context.addInitScript(() => localStorage.setItem("tomo3d.graphics.quality.v1",
      JSON.stringify({volumetricClouds:false,lodEnabled:true})));
    const page=await context.newPage();
    page.setDefaultTimeout(18000);
    page.on("pageerror",error => errors.push(error.message));
    await page.exposeFunction("reportQuadSmokeContextLoss",() => glLost.push(1));
    await page.goto(origin.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input");
    const logs=page.locator(".command-bar__log-text");
    const canvas=page.locator("canvas[data-model-viewport='true']");
    await canvas.waitFor();
    await canvas.evaluate(element => {
      element.addEventListener("webglcontextlost",() => window.reportQuadSmokeContextLoss());
    });
    async function command(text, acknowledgment) {
      await input.fill(text);
      await input.press("Enter");
      await logs.last().filter({hasText:acknowledgment}).waitFor();
    }
    const snapshot=async() => {
      const [download]=await Promise.all([page.waitForEvent("download"),
        page.getByRole("button",{name:"Save",exact:true}).first().click()]);
      const chunks=[];
      for await (const x of await download.createReadStream()) chunks.push(x);
      return JSON.parse(Buffer.concat(chunks).toString("utf8"));
    };
    const clean=await snapshot();
    const boxes=[
      box("QuadGreen",[-24,-6,3],6,[20,197,48]),
      box("QuadMagenta",[24,7,3],6,[181,28,184]),
      box("QuadNeutral",[0,0,0.5],2,[127,138,154]),
    ];
    const project={...clean,name:"Synthetic quad viewport smoke",meshes:boxes,
      layers:boxes.map(mesh=>({name:mesh.layer,color:mesh.color})),activeLayer:boxes[0].layer,
      displayMode:"shaded",options:{...clean.options,
        grid:{...clean.options.grid,showAxes:false,showGrid:false},
        render:{...clean.options.render,shadowsEnabled:false,groundShadowPlane:false},
        displayOverrides:{...clean.options.displayOverrides,showEdges:false},
      }};
    await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
      name:"quad-smoke.tomo3d.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(project)),
    });
    await logs.last().filter({hasText:/Opened project.*quad-smoke\.tomo3d\.json/i}).waitFor();
    await command("4View",/4View.*split/i);
    await command("ZEA",/ZoomExtents: fitting all objects in all viewports/i);
    const boxRect=await canvas.boundingBox();
    const sample=(action="scan") => canvas.evaluate(scanFrame,action);
    const move=async(x,y)=>page.mouse.move(boxRect.x+x*boxRect.width,boxRect.y+y*boxRect.height);
    async function waitForStableFrame(accept) {
      let stable = 0, previous;
      for (let tries=0;tries<32;tries++) {
        const frame=await sample();
        const now=JSON.stringify(frame);
        stable=accept(frame)&&previous===now ? stable+1 : 0;
        if (stable>=2) return frame;
        previous=now;
        await page.waitForTimeout(110);
      }
      assert.fail("Expected a stable synthetic canvas for the requested viewport phase");
    }
    await page.waitForTimeout(400);
    const fit = await waitForStableFrame(s => s[0].green>50&&s[0].magenta>50&&s[1].green>50&&s[1].magenta>50);
    console.log("fit",fit);
    // Zoom into Perspective only. Top/Front cameras stay fixed and must retain
    // the original color silhouettes even when Perspective cannot see them.
    await move(.77,.25);
    await page.mouse.wheel(0,-2200);
    await page.waitForTimeout(300);
    const perspectiveExcludesOne = (s) =>
      s[1].green < fit[1].green*.2 || s[1].magenta < fit[1].magenta*.2;
    const zoomed=await waitForStableFrame(perspectiveExcludesOne);
    console.log("zoomed",zoomed);
    assert(zoomed[1].green<fit[1].green*.2||zoomed[1].magenta<fit[1].magenta*.2,
      "Perspective zoom must move at least one colored object outside its pane.");
    function assertStableOutsidePerspective(frame, baseline, label) {
      for (const pane of [0,2,3]) for (const key of ["green","magenta"]) {
        const tolerance = Math.max(16,Math.ceil(baseline[pane][key]*.02));
        assert(Math.abs(frame[pane][key]-baseline[pane][key])<=tolerance,
          `${label}: pane ${pane} ${key} changed ${baseline[pane][key]}→${frame[pane][key]} outside tolerated ${tolerance} pixels`);
      }
    }
    assertStableOutsidePerspective(zoomed,fit,"Perspective zoom");
    for (const [x,y] of [[.25,.25],[.75,.25]]) {
      await move(x,y);
      await page.waitForTimeout(250);
      assertStableOutsidePerspective(await sample(),fit,"active pane return");
    }
    const absent=zoomed[1].green<fit[1].green*.2?"green":"magenta";
    const layer=absent==="green"?"QuadGreen":"QuadMagenta";
    await sample("remember");
    await command(`SelLayer Layer=${layer}`,new RegExp(`SelLayer ${layer}: 1 object`,"i"));
    await page.waitForTimeout(300);
    const selectedPixels=await sample("diff");
    console.log("selected pixel differences by pane",selectedPixels);
    assert(selectedPixels[0]>40,
      "The newly selected off-Perspective object must show an actual selection highlight in Top.");
    assert(selectedPixels[1]<=16,
      "The selection outside Perspective must not affect its displayed canvas.");
    await command("SelNone",/SelNone: selection cleared/i);
    await page.waitForTimeout(300);
    assertStableOutsidePerspective(await sample(),fit,"deselect");
    const after=await snapshot();
    assert.deepEqual(after.meshes.map(({id,positions,indices})=>({id,positions,indices})),
      boxes.map(({id,positions,indices})=>({id,positions,indices})),
      "Viewport and selection transitions must never mutate mesh ownership or geometry.");
    assert.deepEqual(after.hiddenMeshIds ?? [],[]);
    assert.deepEqual([external,errors,glLost],[[],[],[]]);
    console.log("PASS quad view isolation, selection, deselection, and unchanged mesh data");
  } finally {
    await browser.close();
  }
}
run().catch(error => { console.error(error); process.exitCode=1; });
