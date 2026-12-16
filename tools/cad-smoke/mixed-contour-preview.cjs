// Serve ONLY the built independent probe on loopback. This test uses no full app,
// WebGL, external resources, source files, private drawings, or model commands.
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) &&
  !url.username&&!url.password && url.pathname==="/scripts/probe-mixed-contour-preview.html");

(async function(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--disable-gpu"]});
  try {
    const context=await browser.newContext({viewport:{width:900,height:720},deviceScaleFactor:2,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      if(new URL(route.request().url()).origin===url.origin) return route.continue();
      outside.push(route.request().url());return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||25000));
    page.on("pageerror",e=>errors.push(e.message));
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const button=name=>page.getByRole("button",{name,exact:true});
    const region=page.getByRole("region",{name:"Calibrated contours, read-only"});
    const pick=region.getByRole("combobox",{name:"Contour to read"});
    const graphic=region.getByRole("img",{name:"Read-only Top contour preview"});
    const shape=graphic.locator("path");
    const normal=page.getByLabel("Mock normal model selection");
    await button("Start synthetic review").click();
    await button("Receive latest reply").click();
    await pick.waitFor();
    assert.equal(await pick.inputValue(),"","reading never defaults to a candidate");
    assert.equal(await graphic.count(),0);
    assert.equal(await pick.locator("option").count(),3);
    assert(!(await page.locator("body").innerText()).includes("SYNTHETIC-TEXT-MARKER"));

    await pick.selectOption("contour-1");
    await graphic.waitFor();
    assert.match(await region.innerText(),/Plane Z 0\.5 m.*Net geometric area 29\.497787 m².*1 inner loop/s);
    const originalPath=await shape.getAttribute("d");
    const actual=await shape.evaluate(path=>{
      const svg=path.ownerSVGElement;
      const data=new DOMPoint(.93,-.25);
      const display=data.matrixTransform(path.getScreenCTM());
      return {fillRule:getComputedStyle(path).fillRule,svgPointer:getComputedStyle(svg).pointerEvents,
        pathPointer:getComputedStyle(path).pointerEvents,
        arcCap:path.isPointInFill(data),outsideArc:path.isPointInFill(new DOMPoint(.95,-.06)),
        hole:path.isPointInFill(new DOMPoint(.25,-.25)),
        hit:document.elementFromPoint(display.x,display.y)?.tagName.toLowerCase(),
        x:display.x,y:display.y};
    });
    assert.match(originalPath,/ A /);
    assert.equal(actual.fillRule,"evenodd");
    assert.equal(actual.arcCap,true,"real circular cap beyond its chord is filled");
    assert.equal(actual.outsideArc,false,"the rendered boundary is rounded, not its bounding box");
    assert.equal(actual.hole,false,"a certified inner curve cuts a real SVG hole");
    assert.equal(actual.svgPointer,"none");assert.equal(actual.pathPointer,"none");
    assert.notEqual(actual.hit,"svg");assert.notEqual(actual.hit,"path");
    await page.mouse.click(actual.x,actual.y);
    assert.equal(await pick.inputValue(),"contour-1");
    assert.equal(await normal.innerText(),"Normal picks: 0");
    await button("Mock normal CAD pick").click();
    assert.equal(await normal.innerText(),"Normal picks: 1","normal pick state is independently operational");

    const initial=(await graphic.getAttribute("viewBox")).split(" ").map(Number);
    await button("Zoom in preview").click();
    const zoom=(await graphic.getAttribute("viewBox")).split(" ").map(Number);
    assert(Math.abs(zoom[2]*2-initial[2])<1e-12 && Math.abs(zoom[3]*2-initial[3])<1e-12);
    assert.equal(await shape.getAttribute("d"),originalPath);
    assert.equal(await normal.innerText(),"Normal picks: 1");
    await button("Fit").click();
    assert.deepEqual((await graphic.getAttribute("viewBox")).split(" ").map(Number),initial);

    await pick.selectOption("contour-7");
    assert.equal((await shape.getAttribute("d")).includes(" A "),false);
    await pick.selectOption("");
    assert.equal(await graphic.count(),0);
    await button("Start synthetic review").click();
    await button("Deliver stale reply").click();
    assert.equal(await region.count(),0);
    await button("Receive latest reply").click();
    assert.equal(await pick.inputValue(),"");
    await pick.selectOption("contour-1");
    await button("Replace mock document").click();
    assert.equal(await region.count(),0);
    await button("Receive latest reply").click();
    assert.equal(await region.count(),0);
    assert.deepEqual(outside,[]);assert.deepEqual(errors,[]);
    console.log("PASS independent Chromium DPR2: authentic SVG arc/hole, zoom and fit, no shape hit or model selection, no default/old-document preview, no outbound requests");
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
