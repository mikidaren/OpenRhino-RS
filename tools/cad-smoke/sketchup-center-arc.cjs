// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/sketchup-center-arc.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const { chromium }=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);

function circleFor(points){
  // The synthetic plane is y=z through world origin. Recover the circle
  // independently from persisted samples in its plane, not from tool state.
  const local=points.map(({x,y,z})=>[x,(y+z)*Math.SQRT1_2]);
  const [a,b,c]=[local[0],local[Math.floor(local.length/2)],local.at(-1)];
  const dx=b[0]-a[0],dy=b[1]-a[1],ux=c[0]-a[0],uy=c[1]-a[1];
  const det=2*(dx*uy-dy*ux), dd=dx*dx+dy*dy,uu=ux*ux+uy*uy;
  assert(Math.abs(det)>1e-8,"distinct non-collinear authored samples");
  const center=[a[0]+(uy*dd-dy*uu)/det,a[1]+(dx*uu-ux*dd)/det];
  const radius=Math.hypot(a[0]-center[0],a[1]-center[1]);
  for(const [x,y] of local)assert(Math.abs(Math.hypot(x-center[0],y-center[1])-radius)<=radius*1e-8);
  const start=[a[0]-center[0],a[1]-center[1]],end=[c[0]-center[0],c[1]-center[1]];
  return {radius,sweep:Math.atan2(start[0]*end[1]-start[1]*end[0],start[0]*end[0]+start[1]*end[1])};
}
async function run(){
  console.log("START native Center Arc Chromium");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1360,height:906},deviceScaleFactor:.67,locale:"en-US",acceptDownloads:true,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const target=new URL(route.request().url());
      if(target.origin===url.origin)return route.continue();
      outside.push(target.origin);return route.abort();
    });
    const page=await context.newPage();page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||65000));
    page.on("pageerror",e=>errors.push(e.message));
    const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:180000});assert(response?.ok());
    const canvas=page.locator(".viewport3d canvas").first();
    await canvas.waitFor({state:"visible",timeout:150000});
    const tool=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
    const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
    const prompt=page.locator(".command-bar__prompt-text");
    const centerArc=tool.getByRole("button",{name:"Center arc",exact:true});
    const oldArc=tool.getByRole("button",{name:"2-point arc",exact:true});
    async function command(text){await input.fill(text);await input.press("Enter");}
    async function last(text){
      await logs.last().filter({hasText:text}).waitFor({state:"attached"}).catch(async err=>{
        throw Error(err.message+"; workbench tail: "+(await logs.allTextContents()).slice(-8).join(" | "));
      });
    }
    async function click(locator,x=.5,y=.5){
      await locator.waitFor({state:"visible"});
      assert(await locator.isEnabled());
      const bounds=await locator.boundingBox();
      assert(bounds);
      const xy=[bounds.x+bounds.width*x,bounds.y+bounds.height*y];
      assert(await locator.evaluate((el,[px,py])=>el.contains(document.elementFromPoint(px,py)),xy));
      await page.mouse.click(...xy);
    }
    async function save(){
      const [file]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const item of await file.createReadStream())chunks.push(item);
      const {savedAt,...project}=JSON.parse(Buffer.concat(chunks));return project;
    }
    const center=[.43,.57],start=[.59,.57],end=[.43,.39];
    async function firstTwo(){
      await click(centerArc);
      assert.equal(await centerArc.getAttribute("aria-pressed"),"true");
      assert.equal(await oldArc.getAttribute("aria-pressed"),null);
      await prompt.filter({hasText:"Center of arc:"}).waitFor({state:"attached"});
      await click(canvas,...center);
      await prompt.filter({hasText:"Arc start point:"}).waitFor({state:"attached"});
      await click(canvas,...start);
      await prompt.filter({hasText:"Arc end direction:"}).waitFor({state:"attached"});
    }

    await page.getByRole("combobox",{name:"Controls",exact:true}).selectOption("sketchup");
    await command("Top");await last("Viewport: Top.");
    await command("CPlane3Pt Origin=0,0,0 XPoint=1,0,0 YPoint=0,1,1");await last(/CPlane: 3-Point/);
    const before=await save();
    assert.equal(before.curves.length,0);
    await firstTwo();
    await page.keyboard.press("Escape");
    await prompt.filter({hasText:"Arc end direction:"}).waitFor({state:"detached"});
    assert.deepEqual(await save(),before,"Escape after two genuine viewport picks writes nothing");

    await firstTwo();
    await click(canvas,...end);
    await last(/ArcCenter: radius.+90\.0° CCW/);
    const after=await save();
    assert.equal(after.meshes.length,0);assert.equal(after.curves.length,1);
    const curve=after.curves[0];
    assert.equal(curve.kind,"Arc");assert.equal(curve.closed,false);
    assert(curve.points.length>10);
    for(const point of curve.points)assert(Math.abs(point.y-point.z)<1e-8,"all persisted samples lie on actual tilted CPlane");
    const geometry=circleFor(curve.points);
    assert(geometry.radius>0 && Math.abs(geometry.sweep-Math.PI/2)<1e-8,"a real quarter arc, not a chord or a world-XY approximation");
    await page.keyboard.press("Control+z");await last("Undo — reverted the last change");
    assert.deepEqual(await save(),before);

    await click(oldArc);
    await prompt.filter({hasText:"Start point of arc:"}).waitFor({state:"attached"});
    assert.equal(await oldArc.getAttribute("aria-pressed"),"true");
    assert.equal(await centerArc.getAttribute("aria-pressed"),null);
    await page.keyboard.press("Escape");
    await prompt.filter({hasText:"Start point of arc:"}).waitFor({state:"detached"});
    assert.deepEqual(await save(),before);
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
    console.log("PASS native Center Arc: toolbar and real canvas clicks build a tilted quarter arc; Cancel and one Undo write no orphan; original arc remains distinct");
  }finally{await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
