// A visual/geometry smoke for the standalone shell or the real local workbench.
// No document is opened or changed; the temporary context is discarded.
// node tools/cad-smoke/sketchup-tray-visual.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");

const FRAME={width:1920,height:860}, NARROW={width:420,height:432};
const expectColor=(actual, expected, name)=>{
  assert(Array.isArray(actual) && actual.length===4 && actual[3]===255 &&
    expected.every((v,i)=>Math.abs(actual[i]-v)<=2),`${name} paint: ${JSON.stringify(actual)}`);
};

async function metrics(tray) {
  return tray.evaluate(el=>{
    const read=node=>{
      const r=node.getBoundingClientRect(),s=getComputedStyle(node);
      return {x:r.x,y:r.y,width:r.width,height:r.height,fill:s.backgroundColor,
        separator:s.borderBottomWidth,separatorColor:s.borderBottomColor};
    };
    const title=el.querySelector(".tomo-su-tray__title-bar"),text=title.querySelector(".tomo-su-tray__title");
    const scroll=el.querySelector(".tomo-su-tray__scroll");
    const rows=[...el.querySelectorAll(".tomo-su-tray__section:not([hidden]) .tomo-su-tray__section-bar")];
    const b=getComputedStyle(scroll);
    const range=document.createRange();range.selectNodeContents(text);
    return {tray:read(el),title:read(title),titleTextInset:range.getBoundingClientRect().left-el.getBoundingClientRect().left,
      rows:rows.map(read),
      scroll:{overflow:b.overflowY,overscroll:b.overscrollBehaviorY,actual:scroll.scrollHeight,client:scroll.clientHeight}};
  });
}

async function rasterColors(page,tray,dimensions) {
  const from=(box,dy)=>[Math.floor(dimensions.tray.width*.59),Math.floor(box.y-dimensions.tray.y+dy)];
  const points={
    title:from(dimensions.title,8),
    section:from(dimensions.rows[0],8),
    separator:from(dimensions.rows[0],dimensions.rows[0].height-1.5),
  };
  const raw=await tray.screenshot({animations:"disabled",scale:"css"});
  if(process.env.CAD_TRAY_VISUAL_PNG) require("node:fs").writeFileSync(process.env.CAD_TRAY_VISUAL_PNG,raw);
  const result=await page.evaluate(async({png,points})=>{
    const bytes=Uint8Array.from(atob(png),s=>s.charCodeAt(0));
    const bitmap=await createImageBitmap(new Blob([bytes],{type:"image/png"}));
    const canvas=new OffscreenCanvas(bitmap.width,bitmap.height);
    const ctx=canvas.getContext("2d",{willReadFrequently:true});
    ctx.drawImage(bitmap,0,0);
    return Object.fromEntries(Object.entries(points).map(([key,[x,y]])=>[key,[...ctx.getImageData(x,y,1,1).data]]));
  },{png:raw.toString("base64"),points});
  expectColor(result.title,[230,233,240],"title");
  expectColor(result.section,[220,224,232],"section header");
  expectColor(result.separator,[250,251,254],"separator");
  return result;
}

async function verifyTrayVisual(page) {
  const tray=page.locator(".tomo-su-tray");
  const pin=tray.locator('.tomo-su-tray__title-bar button[aria-pressed]');
  const scroll=tray.locator(".tomo-su-tray__scroll");
  await tray.waitFor();
  assert.equal(await tray.count(),1,"one right workbench tray");
  const wide=await metrics(tray);
  assert(wide.tray.width>=530 && wide.tray.width<=550,`1920px tray width ${wide.tray.width}`);
  assert(wide.tray.x+wide.tray.width>=FRAME.width-2,"tray meets the right edge");
  assert(Math.abs(wide.titleTextInset-10)<=1,`title label inset ${wide.titleTextInset}`);
  assert.equal(wide.tray.fill,"rgb(241, 243, 248)");
  assert.equal(wide.rows.length,3);
  for(const bar of [wide.title,...wide.rows]) {
    assert(Math.abs(bar.height-40)<=1,`wanted 40px chrome, got ${bar.height}px`);
    assert.equal(bar.separator,"2px");
  }
  assert.equal(wide.scroll.overflow,"auto");
  assert.equal(wide.scroll.overscroll,"contain");
  const paints=await rasterColors(page,tray,wide);

  await pin.focus();
  await page.keyboard.press("Tab");
  const focus=await tray.evaluate(t=>{
    const button=document.activeElement,s=getComputedStyle(button);
    return {contained:t.contains(button),visible:button.matches(":focus-visible"),
      outline:s.outlineColor,style:s.outlineStyle,width:s.outlineWidth};
  });
  assert(focus.contained && focus.visible);
  assert.equal(focus.outline,"rgb(32, 89, 154)");
  assert.equal(focus.style,"solid");
  assert.equal(focus.width,"2px");

  await page.setViewportSize(NARROW);
  for(const button of await tray.locator(".tomo-su-tray__disclosure").all()) {
    if(await button.getAttribute("aria-expanded")==="false") await button.click();
  }
  const narrow=await metrics(tray);
  assert(narrow.tray.width>=190 && narrow.tray.width<=224,`420px tray width ${narrow.tray.width}`);
  assert(narrow.scroll.actual>narrow.scroll.client,"three expanded sections require isolated scrolling");
  const titleY=(await pin.boundingBox()).y;
  const windowY=await page.evaluate(()=>window.scrollY);
  const movement=await scroll.evaluate(el=>{
    el.scrollTop=0;
    el.scrollTop=Math.min(180,el.scrollHeight-el.clientHeight);
    return el.scrollTop;
  });
  assert(movement>0,"tray actually scrolls");
  assert.equal((await pin.boundingBox()).y,titleY,"title remains fixed while panel content scrolls");
  assert.equal(await page.evaluate(()=>window.scrollY),windowY,"tray scroll leaves page/model layout alone");
  return {wide,paints,focus,narrow,movement,devicePixelRatio:await page.evaluate(()=>devicePixelRatio)};
}

async function main() {
  const target=new URL(process.argv[2]);
  assert(target.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(target.hostname) &&
    !target.username && !target.password,"Only an isolated loopback page may be tested");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:FRAME,deviceScaleFactor:1.5,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const origin=new URL(route.request().url()).origin;
      if(origin===target.origin)return route.continue();
      outside.push(origin);return route.abort();
    });
    await context.addInitScript(()=>{
      localStorage.setItem("tomo3d.viewportInteraction.v1","sketchup");
    });
    const page=await context.newPage();
    page.on("pageerror",e=>errors.push(e.message));
    await page.goto(target.href,{waitUntil:"domcontentloaded"});
    const result=await verifyTrayVisual(page);
    assert.deepEqual(errors,[]);
    assert.deepEqual(outside,[]);
    console.log(JSON.stringify(result));
  }finally{await browser.close();}
}

module.exports={verifyTrayVisual};
if(require.main===module)main().catch(e=>{console.error(e);process.exitCode=1;});
