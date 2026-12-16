// With no URL: fast Chromium layout proof using the real tray/workspace CSS.
// With a loopback URL: also check the actual App, using a blank 3D workspace.
// node tools/cad-smoke/sketchup-tray-layout-stability.cjs [http://127.0.0.1:1420/]
const assert=require("node:assert/strict");
const fs=require("node:fs");
const {join}=require("node:path");
const {chromium}=require("playwright-core");
const root=join(__dirname,"../../apps/desktop/src");
const equal=(a,b,message)=>assert(Math.abs(a-b)<.1,`${message}: ${a} / ${b}`);

async function layout(page) {
  return page.evaluate(()=>{
    function rect(s){
      const node=document.querySelector(s);
      if(!node)return null;
      const {x,y,width,height,right}=node.getBoundingClientRect();
      return {x,y,width,height,right,visibility:getComputedStyle(node).visibility};
    }
    const canvas=document.querySelector("canvas[data-model-viewport]");
    return {frame:rect(".workspace"),viewport:rect(".split-panes"),host:rect(".tomo-su-workbench-tray"),
      tray:rect(".tomo-su-tray"),slot:rect(".workspace > :is(.right-rail,.right-dock)"),
      canvas:canvas?[canvas.clientWidth,canvas.clientHeight,canvas.width,canvas.height]:null};
  });
}

async function cssProof(browser) {
  const p=await browser.newPage({viewport:{width:1400,height:520}});
  const read=relative=>fs.readFileSync(join(root,relative),"utf8");
  const shell="components/sketchUpTray/";
  const css=["styles/tokens.css","styles/layout.css","styles/toolbars.css",
    shell+"SketchUpTray.css",shell+"SketchUpWorkbenchTray.css"].map(read).join("\n");
  const readStage=async(state,slot)=>{
    const legacy=slot==="dock";
    const rail=legacy
      ? '<aside class="right-dock" style="flex:none;width:260px;min-width:260px"><button>Legacy</button></aside>'
      : '<nav class="right-rail"><button>Open Default Tray</button></nav>';
    await p.setContent(`<style>${css}</style><main class="workspace" style="position:relative;height:520px">
      <div class="sketchup-tool-strip" style="flex:none;width:90px"></div><div class="split-panes">Model</div>
      ${state!=="closed"?`<div class="tomo-su-workbench-tray ${state==="peek"?"is-floating":""}">
        <aside class="tomo-su-tray">Default Tray</aside></div>`:""}
      ${state==="pinned"?"":rail}
    </main>`);
    if(state==="peek")await p.locator(".workspace > :is(.right-rail,.right-dock)").evaluate(el=>{el.style.visibility="hidden";});
    return layout(p);
  };
  const cases=[];
  for(const width of [450,760,1400,1920]){
    await p.setViewportSize({width,height:520});
    const pinned=await readStage("pinned","rail");
    equal(pinned.tray.right,pinned.frame.right,"Pinned tray must end at the right workspace edge");
    equal(pinned.host.width,pinned.tray.width,"The visible tray and its slot have the same width");
    for(const slot of ["rail","dock"]){
      const closed=await readStage("closed",slot),peek=await readStage("peek",slot);
      equal(closed.viewport.width,peek.viewport.width,"Peek cannot reflow the model");
      equal(closed.slot.width,peek.slot.width,"The real fallback slot retains its width");
      equal(peek.tray.right,peek.frame.right,"Floating tray must end at the same right edge");
      assert.equal(peek.slot.visibility,"hidden");
      cases.push({width,slot,modelWidth:peek.viewport.width,trayWidth:pinned.tray.width,
        dockGap:pinned.frame.right-pinned.tray.right,peekDelta:peek.viewport.width-closed.viewport.width});
    }
  }
  await p.close();
  console.log(JSON.stringify({cssProof:cases}));
}

async function appProof(browser,target) {
  const p=await browser.newPage({viewport:{width:1400,height:780},locale:"en-US"});
  p.setDefaultTimeout(28000);
  const outside=[],errors=[];
  await p.route("**/*",r=>{
    const o=new URL(r.request().url()).origin;
    if(o===target.origin)return r.continue();
    outside.push(o);return r.abort();
  });
  p.on("pageerror",e=>errors.push(e.message));
  await p.addInitScript(()=>{
    localStorage.setItem("tomo3d.viewportInteraction.v1","sketchup");
    localStorage.setItem("tomo.workbench.layout.v1","viewport");
  });
  await p.goto(target.href,{waitUntil:"domcontentloaded",timeout:90000});
  const tray=p.getByRole("complementary",{name:"Default Tray",exact:true});
  const canvas=p.locator("canvas[data-model-viewport]").first();
  const open=p.getByRole("button",{name:"Open Default Tray",exact:true});
  const btn=name=>tray.getByRole("button",{name,exact:true});
  const pin=btn("Pin tray"),cmd=p.locator(".command-bar__input");
  const frame=()=>p.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  const focused=locator=>locator.evaluate(el=>el===document.activeElement);
  const hoverOutside=async()=>{const b=await canvas.boundingBox();await p.mouse.move(b.x+20,b.y+160);await frame();};
  async function keyboardOpen(){
    await open.press("Enter");
    await tray.waitFor();
    await frame();
    assert(await focused(btn("Materials")),"Keyboard opens to the first heading");
  }
  async function explicitClose(){
    await btn("Close tray").press("Enter");
    await open.waitFor();
    await frame();
    assert(await focused(open),"Explicit close must restore the opener focus");
  }
  function sameView(after,before,label) {
    for(const dim of ["x","y","width","height"])equal(after.viewport[dim],before.viewport[dim],label);
    assert.deepEqual(after.canvas,before.canvas,label+" (canvas CSS/drawing-buffer dimensions)");
  }
  async function observeWidth() {
    await p.evaluate(()=>{
      window.trayLayoutObserver?.disconnect();
      window.trayLayoutWidths=[];
      const pane=document.querySelector(".split-panes");
      window.trayLayoutObserver=new ResizeObserver(()=>{
        window.trayLayoutWidths.push(pane.getBoundingClientRect().width);
      });
      window.trayLayoutObserver.observe(pane);
    });
    await frame();
  }
  async function noWidthSwing(expected) {
    const results=await p.evaluate(()=>[...window.trayLayoutWidths]);
    assert(results.length>=1,"Observer must see the starting frame");
    for(const observed of results)equal(observed,expected,"No transient viewport width change");
  }
  await canvas.waitFor({timeout:120000});
  await tray.waitFor({timeout:120000});
  await frame();
  await canvas.evaluate(el=>{window.trayLayoutOriginalCanvas=el;});
  const pinned=await layout(p);
  console.log(JSON.stringify({appReady:pinned.viewport.width}));
  await explicitClose();
  const rail=await layout(p);
  await keyboardOpen();
  await pin.press("Space");
  await frame();
  let peek=await layout(p);
  assert.equal(peek.slot.visibility,"hidden");
  assert.equal(await open.count(),0,"The obscured rail does not offer its controls");
  sameView(peek,rail,"Floating rail peek preserves the viewport");
  // Keep the pointer in the overlay before moving it out with keyboard focus retained.
  await pin.hover();await hoverOutside();
  assert(await tray.isVisible()&&await focused(pin),"Focus alone must hold the peek");
  await pin.hover();await cmd.focus();await frame();
  assert(await tray.isVisible(),"Pointer alone must hold the peek");
  await hoverOutside();await tray.waitFor({state:"hidden"});await frame();
  assert(await focused(cmd),"Auto-hide may not steal external focus");
  sameView(await layout(p),rail,"Rail auto-hide preserves the viewport");
  await observeWidth();
  await keyboardOpen();
  sameView(await layout(p),rail,"Rail reopen preserves the viewport");
  await explicitClose();
  await noWidthSwing(rail.viewport.width);
  console.log(JSON.stringify({railPreview:peek.viewport.width,railClosed:rail.viewport.width}));

  const properties=p.getByRole("button",{name:/^open properties$/i});
  await properties.click();
  const dock=p.getByRole("complementary",{name:"Rhino dock",exact:true});
  await dock.waitFor();
  await frame();
  const legacy=await layout(p);
  await observeWidth();
  await keyboardOpen();
  peek=await layout(p);
  assert.equal(await dock.count(),0,"The underlying dock is not exposed as a second panel");
  assert.equal(peek.slot.visibility,"hidden");
  sameView(peek,legacy,"Floating legacy-dock peek preserves the viewport");
  await explicitClose();
  sameView(await layout(p),legacy,"Legacy-dock close preserves the viewport");
  await noWidthSwing(legacy.viewport.width);
  await keyboardOpen();
  await pin.press("Space");
  await frame();
  assert.equal(await pin.getAttribute("aria-pressed"),"true");
  sameView(await layout(p),pinned,"Re-pinning restores the original viewport layout");

  await p.setViewportSize({width:450,height:540});
  await frame();
  const narrow=await layout(p);
  equal(narrow.tray.right,narrow.frame.right,"Narrow actual tray ends flush right");
  equal(narrow.host.width,narrow.tray.width,"Narrow wrapper cannot reserve a wider blank slot");
  equal(narrow.tray.width,238.5,"Narrow tray uses its capped responsive width");
  assert(narrow.viewport.width>0);
  assert(await canvas.evaluate(el=>el===window.trayLayoutOriginalCanvas),"Tray toggles never recreate the production viewport");
  assert.deepEqual({outside,errors},{outside:[],errors:[]});
  console.log(JSON.stringify({legacyPreview:peek.viewport.width,legacyClosed:legacy.viewport.width,
    narrow:{right:narrow.tray.right,viewport:narrow.viewport.width,trayWidth:narrow.tray.width}}));
  await p.close();
}

(async()=>{
  const target=process.argv[2]&&new URL(process.argv[2]);
  if(target)assert(target.protocol==="http:"&&["localhost","127.0.0.1","[::1]"].includes(target.hostname)&&!target.username&&!target.password);
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage",...(target?["--use-angle=swiftshader","--enable-unsafe-swiftshader"]:[])]});
  try {if(target)await appProof(browser,target);else await cssProof(browser);}
  finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
