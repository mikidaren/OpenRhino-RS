// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/cap-translated.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);
const startup=Number(process.env.CAD_STARTUP_MS||180000);
const action=Number(process.env.CAD_TIMEOUT_MS||65000);
const unwrap=({savedAt,...project})=>project;

function shellGeometry(mesh){
  const edges=new Map(),origin=mesh.positions[0];
  const delta=p=>p.map((x,i)=>x-origin[i]);
  let signedVolume=0;
  for(let i=0;i<mesh.indices.length;i+=3){
    const p=mesh.indices.slice(i,i+3).map(id=>mesh.positions[id]);
    const [a,b,c]=p.map(delta);
    signedVolume+=(a[0]*(b[1]*c[2]-b[2]*c[1])+a[1]*(b[2]*c[0]-b[0]*c[2])+a[2]*(b[0]*c[1]-b[1]*c[0]))/6;
    const vertices=p.map(v=>v.join(","));
    for(let j=0;j<3;j++){
      const from=vertices[j],to=vertices[(j+1)%3],key=[from,to].sort().join("|");
      const prev=edges.get(key)??[0,0];edges.set(key,[prev[0]+1,prev[1]+(from<to?1:-1)]);
    }
  }
  return {signedVolume,edges:[...edges.values()]};
}
async function run(){
  console.log("START tilted Cap Chromium");
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1360,height:900},deviceScaleFactor:.67,locale:"en-US",serviceWorkers:"block",acceptDownloads:true});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const target=new URL(route.request().url());
      if(target.origin===url.origin)return route.continue();
      outside.push(target.origin);return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(action);
    page.on("pageerror",error=>errors.push(error.message));
    const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:startup});
    assert(response?.ok());
    await page.locator(".viewport3d canvas").first().waitFor({state:"visible",timeout:startup});
    console.log("Canvas ready");
    const ribbon=page.locator(".rhino-top-toolbar");
    const input=page.locator(".command-bar__input");
    const logs=page.locator(".command-bar__log-text");
    const prompt=page.locator(".command-bar__prompt-text");
    async function command(raw){await input.fill(raw);await input.press("Enter");}
    async function last(needle){
      await logs.last().filter({hasText:needle}).waitFor({state:"attached"}).catch(async err=>{
        throw Error(err.message+"; last workbench messages: "+(await logs.allTextContents()).slice(-9).join(" | "));
      });
    }
    async function click(locator){
      await locator.waitFor({state:"visible"});
      assert(await locator.isEnabled());
      await locator.evaluate(node=>node.scrollIntoView({block:"nearest",inline:"nearest"}));
      const bounds=await locator.boundingBox();
      assert(bounds);
      const xy=[bounds.x+bounds.width/2,bounds.y+bounds.height/2];
      assert(await locator.evaluate((el,[x,y])=>el.contains(document.elementFromPoint(x,y)),xy));
      await page.mouse.click(...xy);
    }
    async function save(){
      const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const chunk of await download.createReadStream())chunks.push(chunk);
      return unwrap(JSON.parse(Buffer.concat(chunks).toString("utf8")));
    }

    await command("Perspective");
    await last("Viewport: Perspective.");
    await command("CPlane3Pt Origin=1,2,4 XPoint=2,2,4 YPoint=1,3,5");
    await last(/CPlane: 3-Point/);
    await click(ribbon.getByRole("tab",{name:"Curve",exact:true}));
    await click(ribbon.getByRole("button",{name:"Rectangle",exact:true}));
    await prompt.filter({hasText:"First corner of rectangle"}).waitFor({state:"attached"});
    await command("1,2,4");
    await prompt.filter({hasText:"Other corner"}).waitFor({state:"attached"});
    const rise=3*Math.SQRT1_2;
    await command(`5,${2+rise},${4+rise}`);
    await last(/Rectangle: W 4\.0 × D 3\.0/);
    await command("Extrude Height=2m Solid=No");
    await last(/Created ExtrudeCrv on layer .*open or unverified mesh/);
    await command("SelNone");
    await last("SelNone: selection cleared.");
    await command("SelMesh");
    await last("SelMesh: 1 object(s) selected.");

    const open=await save();
    assert.equal(open.meshes.length,1);assert.equal(open.curves.length,1);
    const walls=open.meshes[0];
    assert.equal(walls.indices.length,24,"4 existing side quads, no lids");
    assert.equal(shellGeometry(walls).edges.filter(([count])=>count===1).length,8,"two real boundary cycles");
    assert(open.curves[0].points.some((point,i,array)=>point.z!==array[0].z),"genuinely inclined CPlane curve");
    console.log("True inclined workbench rectangle extruded with Solid=No and one selected open shell");
    await click(ribbon.getByRole("tab",{name:"Surface",exact:true}));
    await click(ribbon.getByRole("button",{name:"Cap",exact:true}));
    await last("Cap: filled two exactly translated planar ends.");
    const closed=await save();
    assert.equal(closed.meshes.length,1);assert.deepEqual(closed.curves,open.curves);
    const capped=closed.meshes[0];
    assert.equal(capped.id,walls.id);
    assert.deepEqual(capped.indices.slice(0,walls.indices.length),walls.indices);
    assert.deepEqual(capped.positions.slice(0,walls.positions.length),walls.positions);
    assert.deepEqual(capped.normals.slice(0,walls.normals.length),walls.normals);
    const metric=shellGeometry(capped);
    assert(metric.edges.every(([count,winding])=>count===2&&winding===0),"single consistently closed mesh");
    assert(Math.abs(metric.signedVolume-4*3*2*Math.SQRT1_2)<1e-7,`verified volume ${metric.signedVolume}`);
    await page.keyboard.press("Control+z");
    await last("Undo — reverted the last change");
    assert.deepEqual(await save(),open,"exactly one Undo restores the original open document");
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
    console.log(`PASS toolbar Cap: inclined open shell → closed ${metric.signedVolume.toFixed(6)} m³ → one Undo restores every original wall`);
  }finally{await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
