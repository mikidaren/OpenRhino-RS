// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/workspace-profile-draft-safety.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);

// Nothing from the user's project. Separate boxes make ordinary face picks
// unambiguous and the centered linked block gives an actual Gumball axis.
function box(id,name,layer,cx,color,width=6){
  const x=cx-width/2,X=cx+width/2,y=-3,Y=3,z=0,Z=3;
  const v=[[x,y,z],[X,y,z],[X,Y,z],[x,Y,z],[x,y,Z],[X,y,Z],[X,Y,Z],[x,Y,Z]];
  const faces=[[[0,3,2,1],[0,0,-1]],[[4,5,6,7],[0,0,1]],[[0,1,5,4],[0,-1,0]],
    [[3,7,6,2],[0,1,0]],[[0,4,7,3],[-1,0,0]],[[1,2,6,5],[1,0,0]]];
  const positions=[],normals=[],indices=[];
  for(const [corners,normal] of faces){
    const i=positions.length;
    for(const corner of corners){positions.push(v[corner]);normals.push(normal);}
    indices.push(i,i+1,i+2,i,i+2,i+3);
  }
  return {id,name,layer,color,positions,normals,indices,edges:[],opacity:1,roughness:.52,metalness:.1};
}

async function replay(){
  console.log("START profile drafts and held Gumball Chromium");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1360,height:904},deviceScaleFactor:.67,locale:"en-US",
      acceptDownloads:true,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const target=new URL(route.request().url());
      if(target.origin===url.origin)return route.continue();
      outside.push(target.origin);return route.abort();
    });
    await context.addInitScript(()=>{
      localStorage.setItem("tomo3d.viewportInteraction.v1","sketchup");
      localStorage.setItem("tomo.workbench.layout.v1","viewport");
    });
    const page=await context.newPage();page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||65000));
    page.on("pageerror",error=>errors.push(error.message));
    page.on("dialog",notice=>{
      if(notice.type()==="confirm"&&/Replace the current project/.test(notice.message()))void notice.accept();
      else {errors.push(notice.message());void notice.dismiss();}
    });
    const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:180000});assert(response?.ok());
    const canvas=page.locator("canvas[data-model-viewport]").first();
    await canvas.waitFor({state:"visible",timeout:150000});
    await canvas.evaluate(el=>{window.profileOriginalCanvas=el;});
    const tool=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
    const tray=page.getByRole("complementary",{name:"Default Tray",exact:true});
    const controls=page.getByRole("combobox",{name:"Controls",exact:true});
    const statusSelection=page.locator(".rhino-status-bar__selection-count");
    const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
    const prompt=page.locator(".command-bar__prompt-text");
    const paint=page.locator("[data-whole-object-paint]");
    const edit=page.getByText(/Editing .*Workspace Window.*Double-click empty space/);
    const dragging=page.getByText("Gumball · dragging",{exact:true});
    const gumball=page.getByRole("group",{name:"Gumball numeric input",exact:true});
    const frame=()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    const canvasIdentity=()=>canvas.evaluate(el=>el===window.profileOriginalCanvas);
    async function newProfile(profile){
      await controls.selectOption(profile);
      await tool.waitFor({state:profile==="sketchup"?"visible":"hidden"});
      assert.equal(await controls.inputValue(),profile);
      assert(await canvasIdentity(),"workbench profile controls must keep the same WebGL canvas node");
    }
    // Rhino and SketchUp have different ribbon/panel extents. The same
    // canvas DOM node can resize; derive the next real pointer from the
    // rendered workbench CPlane readout, not a stale canvas percentage.
    async function topWorldPoint(x,y){
      const selector=".rhino-coord-box__value";
      const axes=page.locator(selector);
      const sample=async xy=>{
        const old=(await axes.allTextContents()).join(",");
        await page.mouse.move(...xy);
        await page.waitForFunction(({selector,old})=>{
          const values=[...document.querySelectorAll(selector)].map(n=>n.textContent);
          return values.length===3&&values.join(",")!==old;
        },{selector,old});
        const xyz=(await axes.allTextContents()).map(Number);
        assert(xyz.every(Number.isFinite));
        return xyz;
      };
      const rect=await canvas.boundingBox();assert(rect);
      const probes=[[.38,.37],[.63,.37],[.38,.62]].map(([u,v])=>[rect.x+u*rect.width,rect.y+v*rect.height]);
      // If the first probe is already under the mouse following a previous
      // read, first move somewhere distinctly different.
      await page.mouse.move(rect.x+.50*rect.width,rect.y+.20*rect.height);await frame();
      const start=await sample(probes[0]), sx=await sample(probes[1]), sy=await sample(probes[2]);
      const [ux,uy]=[sx[0]-start[0],sx[1]-start[1]], [vx,vy]=[sy[0]-start[0],sy[1]-start[1]];
      const det=ux*vy-uy*vx;assert(Math.abs(det)>.1,"Top-view probes are linearly independent in world XY");
      const a=((x-start[0])*vy-(y-start[1])*vx)/det;
      const b=(ux*(y-start[1])-uy*(x-start[0]))/det;
      const px=[probes[0][0]+a*(probes[1][0]-probes[0][0]),probes[0][1]+b*(probes[2][1]-probes[0][1])];
      assert(await canvas.evaluate((el,[x,y])=>document.elementFromPoint(x,y)===el,px),"known world point must be on the actual canvas");
      const check=await sample(px);
      assert(Math.hypot(check[0]-x,check[1]-y)<.09&&Math.abs(check[2])<.01,"mapped cursor must see the intended synthetic CPlane location");
      return px;
    }
    async function modelClick(x,y){await page.mouse.click(...await topWorldPoint(x,y));}
    async function command(raw){await input.fill(raw);await input.press("Enter");}
    async function last(needle){
      await logs.last().filter({hasText:needle}).waitFor({state:"attached"}).catch(async e=>{
        throw Error(e.message+"; workbench tail "+(await logs.allTextContents()).slice(-10).join(" | "));
      });
    }
    async function point(locator,x=.5,y=.5){
      await locator.waitFor({state:"visible"});assert(await locator.isEnabled());
      const b=await locator.boundingBox();assert(b);
      const xy=[b.x+b.width*x,b.y+b.height*y];
      assert(await locator.evaluate((el,[a,b])=>el.contains(document.elementFromPoint(a,b)),xy),"actual pointer must hit the requested control");
      return xy;
    }
    async function click(locator,x=.5,y=.5){
      await locator.evaluate(el=>el.scrollIntoView({block:"nearest",inline:"nearest"}));
      await page.mouse.click(...await point(locator,x,y));
    }
    async function save(){
      const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const part of await download.createReadStream())chunks.push(part);
      const {savedAt,...p}=JSON.parse(Buffer.concat(chunks).toString("utf8"));return p;
    }
    async function selected(name){
      await statusSelection.filter({hasText:/\b1 selected\b/}).waitFor({state:"attached"});
      await command("What");
      await last(`What ${name} [`);
    }

    const blank=await save();
    const layer=blank.activeLayer;
    const a=box("source-a","Fixture A",layer,-9,[124,157,190]);
    const b=box("source-b","Fixture B",layer,9,[170,190,140]);
    const linked=box("linked-shape","Window geometry",layer,0,[150,165,180],4);
    const seed={...blank,name:"Workspace profile regression",savedAt:"2026-01-01T00:00:00Z",meshes:[a,b,linked],
      blocks:[{name:"Workspace Window",basePoint:[0,0,0],meshes:[{...linked,id:"linked-definition-mesh"}],curves:[]}],
      blockInstances:[{id:"linked-owner",blockName:"Workspace Window",insertion:[0,0,0],scale:1,angleDeg:0,objectIds:[linked.id]}]};
    await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({name:"loopback-profile-fixture.openrhino.json",
      mimeType:"application/json",buffer:Buffer.from(JSON.stringify(seed))});
    await last(/Opened project .*loopback-profile-fixture/);
    await command("Top");await last("Viewport: Top.");
    await command("ZoomExtents");await last("ZoomExtents: fitting all objects in view.");
    await frame();
    assert(await canvasIdentity());
    const model=await save();
    assert.equal(model.meshes.length,3);assert.equal(model.curves.length,0);assert.equal(model.blockInstances.length,1);
    if(process.env.CAD_PROFILE_AFTER_ARC_ONLY!=="1"){
      await modelClick(-9,0);await selected("Fixture A");

      await click(tool.getByRole("button",{name:"Center arc",exact:true}));
      await prompt.filter({hasText:"Center of arc:"}).waitFor({state:"attached"});
      await click(canvas,.40,.28);
      await prompt.filter({hasText:"Arc start point:"}).waitFor({state:"attached"});
      await click(canvas,.57,.28);
      const thirdPoint=prompt.filter({hasText:"Arc end direction:"});
      await thirdPoint.waitFor({state:"attached"});
      await newProfile("rhino");
      await thirdPoint.waitFor({state:"detached"});
      await selected("Fixture A");
      assert.deepEqual(await save(),model,"canceling the pending arc is not a project write");
      await modelClick(9,0);await selected("Fixture B");
      assert.deepEqual(await save(),model,"a pending three-point arc cannot become a curve after changing controls");
      console.log("PASS half Arc canceled; ordinary Rhino selection works and retains the same prior selected ID");

    }else{
      await newProfile("rhino");
      await modelClick(9,0);await selected("Fixture B");
      console.log("START narrow continuation: ordinary Rhino pick, then brush, component and held Gumball only");
    }

    await newProfile("sketchup");
    await click(tool.getByRole("button",{name:"Paint bucket",exact:true}));
    await click(tray.getByRole("button",{name:"Terracotta",exact:true}));
    await click(tray.getByRole("button",{name:"Paint one whole object",exact:true}));
    await paint.waitFor({state:"visible"});
    await newProfile("rhino");await newProfile("sketchup");
    await paint.waitFor({state:"detached"});
    await selected("Fixture B");
    await modelClick(-9,0);await selected("Fixture A");
    assert.deepEqual(await save(),model,"the previous brush cannot recolor the real object picked after switching back");
    console.log("PASS previous whole-object brush cannot color the next ordinary SketchUp pick");

    await click(tool.getByRole("button",{name:"Components",exact:true}));
    const catalog=page.getByRole("dialog",{name:"Local components",exact:true});
    await click(catalog.getByRole("button",{name:"Workspace Window",exact:true}));
    const insertion=prompt.filter({hasText:"Pick the insertion point for this component"});
    await insertion.waitFor({state:"attached"});
    await newProfile("rhino");await newProfile("sketchup");
    await insertion.waitFor({state:"detached"});
    await selected("Fixture A");
    await modelClick(9,0);await selected("Fixture B");
    assert.deepEqual(await save(),model,"the old component picker cannot create a second owner on a fresh click");
    console.log("PASS armed component revoked; normal selection works before and after without placing a linked instance");

    // A genuine double-click enters the persisted block context. Dialog text
    // from a regular click on the hit-tested arrow verifies the gizmo is Move X,
    // not a pivot or an empty canvas point. Escape that diagnostic numeric popup.
    await page.mouse.dblclick(...await topWorldPoint(0,0));
    await edit.waitFor({state:"visible"});
    await selected("Window geometry");
    const origin=await topWorldPoint(0,0);
    let handle;
    for(const [dx,dy] of [[40,0],[58,0],[75,0],[28,0],[92,0],[46,4],[46,-4],[60,5],[60,-5],[74,7],[74,-7]]){
      const xy=[origin[0]+dx,origin[1]+dy];
      if(!await canvas.evaluate((el,[x,y])=>document.elementFromPoint(x,y)===el,xy))continue;
      await page.mouse.move(...xy);
      if(await canvas.evaluate(el=>el.style.cursor)!=="grab")continue;
      await page.mouse.click(...xy);
      await frame();
      if(await gumball.isVisible()){
        const kind=await gumball.textContent();
        await page.keyboard.press("Escape");await gumball.waitFor({state:"detached"});
        if(kind?.includes("Move X")){handle=xy;break;}
      }
    }
    assert(handle,"positive-X move handle must respond in the real viewport");
    await edit.waitFor({state:"visible"});
    await page.mouse.move(...handle);
    await page.mouse.down();
    await page.mouse.move(handle[0]+50,handle[1],{steps:4});
    await dragging.waitFor({state:"visible"});
    assert.equal(await canvas.evaluate(el=>el.style.cursor),"grabbing");
    // Playwright drives the actual native select input without touching the
    // held physical canvas mouse button. The pending release now belongs to
    // the previous controls even when the profile has switched back again.
    await newProfile("rhino");await newProfile("sketchup");
    await dragging.waitFor({state:"detached"});
    await page.mouse.move(handle[0]+77,handle[1],{steps:2});
    await page.mouse.up();
    await edit.waitFor({state:"visible"});
    await selected("Window geometry");
    assert.deepEqual(await save(),model,"held Move X can neither transform the block nor its definition after switching profiles");
    await page.keyboard.press("Control+z");await last("Undo: nothing to undo.");
    assert.deepEqual(await save(),model,"no canceled tool or physical gesture created an Undo record");
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
    console.log("PASS true held block Gumball canceled across profile roundtrip, original selection/model/context/renderer intact, no Undo");
  }finally{await browser.close();}
}
replay().catch(error=>{console.error(error);process.exitCode=1;});
