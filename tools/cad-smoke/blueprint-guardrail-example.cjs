// Use a trusted loopback app:
// NODE_PATH=/path/to/playwright/node_modules CAD_CHROMIUM=/path/to/chromium `node tools/cad-smoke/blueprint-guardrail-example.cjs http://127.0.0.1:5173/`
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) && !url.username && !url.password);
async function verify(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    const context=await browser.newContext({locale:"en-US",viewport:{width:1600,height:920},deviceScaleFactor:.6,serviceWorkers:"block"});
    const external=[],errors=[];
    await context.route("**/*",r=>{
      if(new URL(r.request().url()).origin===url.origin)return r.continue();
      external.push(r.request().url());return r.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(30000);
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",d=>{if(d.type()==="confirm"&&/Replace the current project/.test(d.message())) void d.accept();else void d.dismiss();});
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const save=async()=>{
      const [d]=await Promise.all([page.waitForEvent("download"),page.getByRole("button",{name:"Save",exact:true}).first().click()]);
      const parts=[];for await(const c of await d.createReadStream())parts.push(c);
      return JSON.parse(Buffer.concat(parts));
    };
    const before=await save();
    assert.equal(before.blueprint.nodes.length,1);
    assert.equal(before.blueprint.nodes[0].id,"event_begin_build");
    assert.equal(before.blueprint.wires.length,0);
    await page.keyboard.press("F4");
    const button=page.getByRole("button",{name:"Guardrail Example",exact:true});
    await button.click();
    await button.waitFor({state:"detached"});
    const staged=await save();
    assert.equal(staged.blueprint.name,"Parametric Guardrail");
    assert.equal(staged.blueprint.nodes.length,19);
    assert.deepEqual(staged.meshes,before.meshes,"preview is not baked");
    assert.deepEqual(staged.curves,before.curves);
    for(const [label,v] of [["立柱数 / Post count",11],["栏杆总高 / Guard height",1.25]]){
      const slider=page.getByLabel(label+" value",{exact:true});
      await slider.fill(String(v));
      await slider.press("Enter");
    }
    const edited=await save();
    assert.deepEqual(edited.meshes,before.meshes);
    assert.equal(edited.blueprint.nodes.find(n=>n.id==="count").params.value.value,11);
    const rows=page.locator(".command-bar__log-text");
    await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({name:"guardrail-native.tomo3d.json",
      mimeType:"application/json",buffer:Buffer.from(JSON.stringify(edited))});
    await rows.filter({hasText:/Opened project.*guardrail-native/}).last().waitFor();
    const reopened=await save();
    assert.deepEqual(reopened.blueprint,edited.blueprint);
    assert.equal(await button.count(),0);
    const compile=page.getByTitle("Compile / Build blueprint (Ctrl+B)",{exact:true});
    await compile.click();
    await page.waitForTimeout(550);
    await page.getByRole("button",{name:"Bake All",exact:true}).click();
    await rows.last().filter({hasText:/baked|Bake.*geometry/i}).waitFor();
    const baked=await save();
    assert.deepEqual(baked.blueprint,reopened.blueprint);
    assert.equal(baked.meshes.length,2);
    const [posts,rail]=baked.meshes;
    assert.equal(posts.indices.length,11*288);
    assert(Math.abs(Math.max(...rail.positions.map(p=>p[2]))-1.25)<1e-9);
    assert.deepEqual(external,[]);assert.deepEqual(errors,[]);
    console.log("Blueprint guardrail: empty-graph discovery, non-destructive live preview, edit, Save/Open and re-evaluation pass");
  }finally{await browser.close();}
}
verify().catch(e=>{console.error(e);process.exitCode=1;});
