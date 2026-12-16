// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium \
//   node tools/cad-smoke/cap-open-extrusion.cjs http://127.0.0.1:5173/ [--baseline]
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
const baseline=process.argv[3]==="--baseline";
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) && !url.username && !url.password);

function boundaries(mesh){
  const map=new Map();
  for(let i=0;i<mesh.indices.length;i+=3)for(let j=0;j<3;j++){
    const edge=[mesh.positions[mesh.indices[i+j]].join(","),mesh.positions[mesh.indices[i+(j+1)%3]].join(",")].sort().join(" / ");
    map.set(edge,(map.get(edge)||0)+1);
  }
  assert([...map.values()].every(n=>n<=2),"not a nonmanifold edge set");
  return [...map.values()].filter(n=>n===1).length;
}
async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1250,height:850},locale:"en-US",serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",r=>{
      const dst=new URL(r.request().url());
      if(dst.origin===url.origin)return r.continue();
      outside.push(dst.origin);return r.abort();
    });
    async function workbench(){
      const page=await context.newPage();
      page.on("pageerror",e=>errors.push(e.message));
      page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||30000));
      await page.goto(url.href,{waitUntil:"domcontentloaded"});
      const input=page.locator(".command-bar__input");
      const logs=page.locator(".command-bar__log-text");
      await logs.filter({hasText:"Blank workspace ready"}).last().waitFor({state:"attached"});
      async function command(text){
        await input.fill(text);await input.press("Enter");
      }
      const last=(text)=>logs.last().filter({hasText:text}).waitFor({state:"attached"}).catch(async e=>{
        throw Error(e.message+"; recent workbench log: "+(await logs.allTextContents()).slice(-6).join(" | "));
      });
      async function save(){
        const [file]=await Promise.all([page.waitForEvent("download"),page.getByRole("button",{name:"Save",exact:true}).first().click()]);
        const parts=[];for await(const part of await file.createReadStream())parts.push(part);
        const {savedAt,...doc}=JSON.parse(Buffer.concat(parts).toString("utf8"));
        return doc;
      }
      return {page,command,last,save};
    }
    const one=await workbench();
    await one.command("Rectangle Width=4 Height=3 Center=0,0,0");
    await one.last("Created Rectangle curve");
    const profile=await one.save();
    assert.equal(profile.curves.length,1);
    assert.equal(profile.curves[0].kind,"Rectangle");
    await one.command("Extrude Height=2m Solid=No");
    await one.last(/Created ExtrudeCrv.*8 triangles.*N\/A/);
    await one.command("Cap");
    if(baseline){
      await one.last("Cap: preselect one visible, unlocked standalone mesh.");
      const stillOpen=await one.save();
      assert.equal(stillOpen.meshes.length,1);
      assert.equal(boundaries(stillOpen.meshes[0]),8);
      await one.command("SelMesh");
      await one.last("SelMesh: 1 object(s) selected");
      await one.command("Cap");
      await one.last("Closed mesh topology verified.");
      const capped=await one.save();
      assert.equal(capped.meshes.length,1);
      assert.equal(capped.meshes[0].id,stillOpen.meshes[0].id);
      assert.equal(boundaries(capped.meshes[0]),0);
      console.log("BASELINE REPRODUCED: immediate Cap refuses; selecting only the same open extrusion makes Cap succeed");
      return;
    }
    await one.last("Closed mesh topology verified.");
    const closed=await one.save();
    assert.equal(closed.meshes.length,1);
    assert.equal(closed.meshes[0].indices.length,36);
    assert.equal(boundaries(closed.meshes[0]),0);
    assert.deepEqual(closed.curves,profile.curves,"source profile remains intact");
    await one.command("Volume");
    await one.last(/Volume total: 24(?:\.0+)? m³/);
    await one.command("Undo");
    await one.last("reverted the last change");
    const open=await one.save();
    assert.equal(open.meshes[0].id,closed.meshes[0].id);
    assert.equal(open.meshes[0].indices.length,24);
    assert.equal(boundaries(open.meshes[0]),8);
    assert.deepEqual(closed.meshes[0].positions.slice(0,open.meshes[0].positions.length),open.meshes[0].positions);
    assert.deepEqual(closed.meshes[0].normals.slice(0,open.meshes[0].normals.length),open.meshes[0].normals);
    assert.deepEqual(closed.meshes[0].indices.slice(0,open.meshes[0].indices.length),open.meshes[0].indices);
    await one.command("SelAll");
    await one.last("SelAll: 2 object(s) selected");
    await one.command("Cap");
    await one.last("Cap: preselect one visible, unlocked standalone mesh.");
    assert.deepEqual(await one.save(),open,"an intentionally mixed curve+mesh selection is still refused");
    await one.command("SelMesh");
    await one.last("SelMesh: 1 object(s) selected");
    await one.command("Cap");
    await one.last("Closed mesh topology verified.");
    assert.deepEqual(await one.save(),closed);
    await one.page.close();

    const four=await workbench();
    for(const [a,b] of [
      ["0,0,0","4,0,0"],["4,0,0","4,3,0"],["4,3,0","0,3,0"],["0,3,0","0,0,0"],
    ]){
      await four.command(`Line ${a} ${b}`);
      await four.last("Created Line curve");
      await four.command("Extrude Height=2m Solid=No");
      await four.last(/Created ExtrudeCrv.*2 triangles.*N\/A/);
    }
    const separate=await four.save();
    assert.equal(separate.meshes.length,4);
    assert.equal(separate.curves.length,4);
    for(const wall of separate.meshes) assert.equal(boundaries(wall),4);
    await four.command("SelMesh");
    await four.last("SelMesh: 4 object(s) selected");
    await four.command("Cap");
    await four.last("Cap: preselect one visible, unlocked standalone mesh.");
    assert.deepEqual(await four.save(),separate,"Cap must not silently weld four separately extruded walls");
    assert.deepEqual(outside,[]);assert.deepEqual(errors,[]);
    console.log("PASS workbench: immediate Cap of one open Rectangle extrusion, 24 m³, one Undo, mixed selection and four separate walls refused");
  }finally{await browser.close();}
}
run().catch(e=>{console.error(e);process.exitCode=1;});
