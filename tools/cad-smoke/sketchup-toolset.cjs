// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium \
//   node tools/cad-smoke/sketchup-toolset.cjs http://127.0.0.1:5173/ [absolute-image-dir]
const assert=require("node:assert/strict");
const fs=require("node:fs");
const path=require("node:path");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) && !url.username && !url.password);
const out=process.argv[3];
const expectMaterialTray=process.env.CAD_TOOLSET_MATERIAL_TRAY==="1";
const dpr=Number(process.env.CAD_TOOLSET_DPR||1);
assert(Number.isFinite(dpr)&&dpr>0);
const startupTimeout=Number(process.env.CAD_TOOLSET_STARTUP_TIMEOUT_MS||120000);
assert(Number.isFinite(startupTimeout)&&startupTimeout>0);
if(out)assert(path.isAbsolute(out) && fs.statSync(out).isDirectory());

function assertRectangularSolid(mesh,face,height){
  const weld=p=>p.map(v=>String(Math.round(v*1e8))).join(",");
  const edges=new Map();
  let volume=0;
  const origin=mesh.positions[0];
  const sub=p=>p.map((v,i)=>v-origin[i]);
  assert(mesh.indices.length>=36 && mesh.indices.length%3===0,"nontrivial triangulation");
  for(let i=0;i<mesh.indices.length;i+=3){
    const tri=mesh.indices.slice(i,i+3).map(index=>mesh.positions[index]);
    const [a,b,c]=tri.map(sub);
    volume+=(a[0]*(b[1]*c[2]-b[2]*c[1])+a[1]*(b[2]*c[0]-b[0]*c[2])+a[2]*(b[0]*c[1]-b[1]*c[0]))/6;
    const keys=tri.map(weld);
    assert.equal(new Set(keys).size,3,"no collapsed triangle");
    for(let k=0;k<3;k++){
      const from=keys[k],to=keys[(k+1)%3],sign=from<to?1:-1;
      const key=[from,to].sort().join("|");
      const current=edges.get(key)??[0,0];
      edges.set(key,[current[0]+1,current[1]+sign]);
    }
  }
  for(const hits of edges.values())assert.deepEqual(hits,[2,0],"every welded edge has two oppositely wound triangles");
  const range=(positions,axis)=>{
    const values=positions.map(p=>p[axis]);
    return Math.max(...values)-Math.min(...values);
  };
  const expected=range(face.positions,0)*range(face.positions,1)*height;
  assert(expected>0 && Math.abs(Math.abs(volume)-expected)<1e-7*Math.max(1,expected),
    `closed extrusion volume ${volume}, expected ${expected}`);
}

async function run(){
  console.log("START: local toolbar replay");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  console.log("PROGRESS Chromium launched");
  try{
    const context=await browser.newContext({viewport:{width:1440,height:978},deviceScaleFactor:dpr,locale:"en-US",serviceWorkers:"block",acceptDownloads:true});
    const external=[],errors=[],localRequestErrors=[];
    await context.route("**/*",route=>{
      const u=new URL(route.request().url());
      if(u.origin===url.origin)return route.continue();
      external.push(u.origin);return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||36000));
    page.on("pageerror",e=>errors.push(e.message));
    page.on("requestfailed",request=>{
      const parsed=new URL(request.url());
      if(parsed.origin===url.origin&&localRequestErrors.length<6)
        localRequestErrors.push([parsed.pathname,request.failure()?.errorText]);
    });
    const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
    const nav=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
    const canvas=page.locator(".viewport3d canvas").first();
    const dock=page.getByRole("complementary",{name:"Rhino dock",exact:true});
    const hint=page.locator("[data-sketch-pull]");
    const prompt=page.locator(".command-bar__prompt-text");
    const btn=(id)=>nav.locator(`button[data-sketchup-tool="${id}"]`);
    async function pointer(locator) {
      await locator.waitFor({state:"visible"});
      assert(await locator.isEnabled(),"live toolbar or chooser control");
      await locator.evaluate(el=>el.scrollIntoView({block:"nearest",inline:"nearest"}));
      const bounds=await locator.boundingBox();
      assert(bounds&&bounds.width>0&&bounds.height>0,"visible toolbar or chooser control");
      const point=[bounds.x+bounds.width/2,bounds.y+bounds.height/2];
      const hit=await locator.evaluate((el,[x,y])=>{
        const actual=document.elementFromPoint(x,y);
        return {inside:!!actual&&el.contains(actual),observed:actual?.tagName,expected:el.getAttribute("aria-label")??el.textContent};
      },point);
      assert(hit.inside,"real pointer is intercepted: "+JSON.stringify(hit));
      await page.mouse.click(...point);
    }
    try{
      const deadline=Date.now()+startupTimeout;
      const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:startupTimeout});
      assert(response?.ok(),"Loopback top-level response must succeed");
      await canvas.waitFor({state:"visible",timeout:Math.max(1,deadline-Date.now())});
    }catch(error){
      const dom=await page.evaluate(()=>({
        ready:document.readyState,title:document.title,controls:!!document.querySelector(".viewport-profile-switch"),
        commandBar:!!document.querySelector(".command-bar__input"),canvas:!!document.querySelector(".viewport3d canvas"),
      })).catch(()=>null);
      throw Error("Toolbar cold-start failed: "+JSON.stringify({dom,errors,localRequestErrors}),{cause:error});
    }
    console.log("PROGRESS actual model canvas ready");
    async function command(text){await input.fill(text);await input.press("Enter");}
    const last=(text)=>logs.last().filter({hasText:text}).waitFor({state:"attached"}).catch(async e=>{
      throw Error(e.message+"; workbench: "+(await logs.allTextContents()).slice(-5).join(" | "));
    });
    async function save(){
      const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const part of await download.createReadStream())chunks.push(part);
      const {savedAt,...project}=JSON.parse(Buffer.concat(chunks).toString("utf8"));
      return project;
    }
    async function click(x,y){
      const box=await canvas.boundingBox();
      assert(box&&box.width>300&&box.height>200);
      await page.mouse.click(box.x+box.width*x,box.y+box.height*y);
    }
    async function collapseDock(){
      if(await dock.isVisible()) await pointer(dock.locator('button[title="Collapse dock"]'));
    }
    await page.getByRole("combobox",{name:"Controls",exact:true}).selectOption("sketchup");
    await nav.waitFor();
    assert.equal(await nav.locator(".sketchup-tool-strip__primary button").count(),40);
    assert.equal(await nav.locator(".sketchup-tool-strip__secondary button").count(),14);
    assert.equal(await btn("select").getAttribute("aria-pressed"),"true");
    await collapseDock();
    const tray=page.getByRole("complementary",{name:"Default Tray",exact:true});
    if(expectMaterialTray){
      const disclosure=tray.getByRole("button",{name:"Materials",exact:true});
      await disclosure.waitFor();
      if(await disclosure.getAttribute("aria-expanded")==="true")await pointer(disclosure);
      assert.equal(await disclosure.getAttribute("aria-expanded"),"false");
    }
    const before=await save();
    await pointer(btn("paint"));
    if(expectMaterialTray){
      await tray.getByRole("group",{name:"Material swatches",exact:true}).waitFor();
      assert.equal(await tray.getByRole("button",{name:"Materials",exact:true}).getAttribute("aria-expanded"),"true");
    }else await dock.getByText("No object selected",{exact:true}).waitFor();
    assert.deepEqual(await save(),before,"Paint Bucket opens the intended panel, not a model write");
    if(expectMaterialTray)await pointer(tray.getByRole("button",{name:"Close tray",exact:true}));
    else await collapseDock();
    console.log("PROGRESS toolbar and actual "+(expectMaterialTray?"Materials tray callback":"Properties fallback"));

    await pointer(btn("axes"));
    let chooser=page.getByRole("dialog",{name:"Construction plane presets"});
    await pointer(chooser.getByRole("button",{name:"World Front",exact:true}));
    await last(/CPlane: World Front/);
    assert.equal((await save()).cplane.name,"World Front");
    await pointer(btn("axes"));
    await pointer(chooser.getByRole("button",{name:"World Top",exact:true}));
    await last(/CPlane: World Top/);
    assert.deepEqual((await save()).meshes,before.meshes,"work plane selection moves no model geometry");
    await pointer(btn("orbit"));
    chooser=page.getByRole("dialog",{name:"Camera views"});
    await pointer(chooser.getByRole("button",{name:"Top",exact:true}));
    await last("Viewport: Top.");
    const blank=await save();
    await pointer(btn("rectangle"));
    await prompt.filter({hasText:"First corner"}).waitFor({state:"attached"});
    assert.equal(await btn("rectangle").getAttribute("aria-pressed"),"true");
    await pointer(btn("select"));
    await prompt.filter({hasText:"First corner"}).waitFor({state:"detached"});
    assert.deepEqual(await save(),blank,"Select cancels an unstarted Rectangle without writing");

    await pointer(btn("rectangle"));
    await prompt.filter({hasText:"First corner"}).waitFor({state:"attached"});
    await click(.42,.56);
    await prompt.filter({hasText:"Other corner"}).waitFor({state:"attached"});
    await click(.58,.40);
    await last(/Rectangle face created/);
    const face=await save();
    console.log("PROGRESS rectangle picked");
    assert.equal(face.meshes.length,1);
    assert.equal(face.meshes[0].indices.length,6);
    assert.equal(face.curves.length,0);
    await pointer(btn("orbit"));
    await chooser.waitFor();
    await page.keyboard.press("Delete");
    await page.keyboard.press("Escape");
    await chooser.waitFor({state:"hidden"});
    assert.deepEqual(await save(),face,"Delete and Esc in the preset chooser cannot edit selected geometry");
    await pointer(btn("tape"));
    await prompt.filter({hasText:/start point of distance/i}).waitFor({state:"attached"});
    await click(.43,.53);
    await prompt.filter({hasText:/end point of distance/i}).waitFor({state:"attached"});
    await click(.56,.46);
    await last(/Distance:/);
    assert.deepEqual(await save(),face,"tape measures with actual viewport picks and creates no guide");
    await pointer(btn("orbit"));
    await pointer(chooser.getByRole("button",{name:"Perspective",exact:true}));
    await last("Viewport: Perspective.");
    await pointer(btn("zoom"));
    await last("ZoomSelected: fitting the selection in view.");
    await pointer(btn("zoomAll"));
    await last("ZoomExtents: fitting all objects in view.");
    await page.waitForTimeout(900);
    assert.deepEqual(await save(),face,"Zoom Extents is a view action only");

    console.log("PROGRESS camera/work plane/tape validated");
    await pointer(btn("push"));
    await hint.filter({hasText:"Pick a Pencil or rectangle face"}).waitFor();
    await click(.5,.5);
    await hint.filter({hasText:"Move along the normal or type a height"}).waitFor();
    await page.keyboard.type("2m");
    await hint.filter({hasText:"Typed preview (2m)"}).waitFor();
    await page.keyboard.press("Enter");
    await hint.waitFor({state:"hidden"});
    const solid=await save();
    console.log("PROGRESS Push/Pull confirmed");
    assert.equal(solid.meshes.length,1);
    const mesh=solid.meshes[0];
    const z=mesh.positions.map(p=>p[2]);
    assert.equal(Math.max(...z)-Math.min(...z),2);
    assertRectangularSolid(mesh,face.meshes[0],2);

    for(const id of ["grid","dots","library","model","shell","subtract","trim","split","letters","unknownView"]){
      const buttons=btn(id);
      assert(await buttons.count()>0);
      for(const button of await buttons.all()){
        assert(await button.isDisabled(),id);
        assert.equal(await button.getAttribute("aria-disabled"),"true",id);
        assert.equal(await button.getAttribute("data-command"),null,id);
        await button.evaluate(el=>el.click());
      }
    }
    assert.deepEqual(await save(),solid,"unidentified, unavailable and dangerous-order buttons command no geometry writes");
    await pointer(btn("angle"));
    await prompt.filter({hasText:"Vertex and two points"}).waitFor({state:"attached"});
    await input.press("Escape");
    await prompt.filter({hasText:"Vertex and two points"}).waitFor({state:"detached"});
    assert.deepEqual(await save(),solid,"angular dimension can be cancelled with zero writes");
    await pointer(btn("angle"));
    await prompt.filter({hasText:"Vertex and two points"}).waitFor({state:"attached"});
    await command("Vertex=1,1,0");
    await command("Point1=5,1,0");
    await command("Point2=4,4,0");
    await command("");
    await last("DimAngle: angular dimension added.");
    const drafted=await save();
    assert.deepEqual(drafted.meshes,solid.meshes);
    assert.deepEqual(drafted.curves,solid.curves);
    const dimension=drafted.annotations.at(-1);
    assert.equal(dimension.kind,"dim_angle");
    const vector=value=>Array.isArray(value)?value:[value.x,value.y,value.z];
    assert.deepEqual(vector(dimension.vertex),[1,1,0]);
    assert.deepEqual(vector(dimension.p1),[5,1,0]);
    assert.deepEqual(vector(dimension.p2),[4,4,0]);
    await pointer(btn("orbit"));
    await pointer(chooser.getByRole("button",{name:"Top",exact:true}));
    await last("Viewport: Top.");
    await pointer(btn("dimension"));
    await prompt.filter({hasText:"First dimension point"}).waitFor({state:"attached"});
    await click(.38,.55);
    await prompt.filter({hasText:"Second dimension point"}).waitFor({state:"attached"});
    await click(.53,.55);
    await prompt.filter({hasText:"Dimension line location"}).waitFor({state:"attached"});
    await click(.48,.65);
    const dimensioned=await save();
    assert.equal(dimensioned.annotations.at(-1).kind,"dim_linear");
    await pointer(btn("text"));
    await prompt.filter({hasText:"Pick point to place Text"}).waitFor({state:"attached"});
    await command("Text=Synthetic label");
    await click(.58,.42);
    const labeled=await save();
    assert.equal(labeled.annotations.at(-1).kind,"text");
    assert.equal(labeled.annotations.at(-1).value,"Synthetic label");
    assert.deepEqual(labeled.meshes,solid.meshes,"drafting tools added annotations only");
    if(out){
      await pointer(btn("orbit"));
      await pointer(chooser.getByRole("button",{name:"Perspective",exact:true}));
      await last("Viewport: Perspective.");
      await page.screenshot({path:path.join(out,"TOMO3D-toolset-wide.png")});
    }

    await page.setViewportSize({width:714,height:545});
    const short=await nav.evaluate(el=>({client:el.clientHeight,scroll:el.scrollHeight}));
    assert(short.scroll>short.client,"short windows preserve all rows via independent rail scrolling");
    assert.equal(await nav.locator(".sketchup-tool-strip__primary button").count(),40);
    await btn("section").scrollIntoViewIfNeeded();
    assert(await nav.evaluate(el=>el.scrollTop>0));
    await nav.evaluate(el=>{el.scrollTop=0;});
    if(out)await page.screenshot({path:path.join(out,"TOMO3D-toolset-compact.png")});
    assert.deepEqual(external,[]);assert.deepEqual(errors,[]);
    console.log("PASS SketchUp toolset: 40+14 slots, Select/Rectangle viewport picks, real 2 m Push/Pull, Properties fallback, Zoom/camera, work planes and measurement, inert unknown/unsupported tools, compact independent scroll");
  }finally{await browser.close();}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
