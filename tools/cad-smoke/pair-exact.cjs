// PAIR_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT; VITE_CANONICAL_KERNEL=1
module.exports=async function pair({p,run,save,open,canvas,wait,cmd,assert}){
  const base=await save(),command="ExactExtrude 3 Pair";
  const wall=(id,x)=>({id,name:id,kind:"Polyline",closed:true,layer:"Default",
    points:[[0,0],[4,0],[4,.25],[0,.25]].map(([u,v])=>({x:x+u,y:v,z:0}))});
  const walls=[wall("west",0),wall("east",6)];
  const setup=async curves=>{await open({...base,curves});await run("SelClosedCrv")};
  const intact=async curves=>{
    const d=await save();
    assert.deepEqual(d.curves,curves);assert.deepEqual(d.meshes,[]);assert.equal(d.schemaVersion,2);
  };
  const depth=async()=>{
    for(let i=0;i<5;i++)if(/nothing to undo/.test(await run("Undo")))return i;
    throw Error("Unexpected undo depth");
  };
  await setup(walls);const baseline=await depth();
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.profiles=[];
    Worker.prototype.postMessage=function(data,...args){
      if(typeof data?.input==="string" && data.input.startsWith("{") && JSON.parse(data.input).op==="createProfile"){
        const i=window.profiles.push({id:JSON.parse(data.input).shellId})-1;
        this.addEventListener("message",({data:reply})=>{
          if(reply.id===data.id) window.profiles[i].ok=JSON.parse(reply.output).ok;
        });
        if(i%2 && window.holdSecond){window.releasePair=()=>post.call(this,data,...args);return;}
      }
      return post.call(this,data,...args);
    };
  });
  const bad=structuredClone(walls);
  [bad[1].points[1],bad[1].points[2]]=[bad[1].points[2],bad[1].points[1]];
  await setup(bad);await run(command);
  await p.waitForFunction(()=>window.profiles[1]?.ok===false,null,{timeout:6000});
  assert.deepEqual(await p.evaluate(()=>window.profiles.map(r=>r.ok)),[true,false]);
  await intact(bad);assert.equal(await depth(),baseline);

  for(const cancel of ["Escape","Open"]){
    await setup(walls);
    const n=await p.evaluate(()=>{window.releasePair=null;window.holdSecond=true;return window.profiles.length+1});
    await run(command);
    await p.waitForFunction(()=>!!window.releasePair,null,{timeout:6000});
    await intact(walls);
    if(cancel==="Escape") await cmd.press("Escape");
    else await open({...base,curves:walls.slice(0,1)});
    await p.evaluate(()=>{window.holdSecond=false;window.releasePair()});
    await p.waitForFunction(i=>window.profiles[i]?.ok===true,n,{timeout:6000});
    await intact(cancel==="Escape"?walls:walls.slice(0,1));
    assert.equal(await depth(),cancel==="Escape"?baseline:0);
  }

  await setup(walls);await run(command);
  await p.getByText(/Pair: 2 independent solids/).first().waitFor({timeout:6000});
  const pair=await save(),[a,b]=pair.canonicalBodies;
  assert.equal(pair.schemaVersion,5);assert.equal(pair.canonicalBodies.length,2);
  assert.notEqual(a.shell.id,b.shell.id);assert.deepEqual(pair.curves,[]);
  assert.deepEqual(await p.evaluate(()=>window.profiles.slice(-2).map(r=>r.id)),[a.shell.id,b.shell.id]);
  await run("Undo");await intact(walls);
  await run("Redo");assert.deepEqual((await save()).canonicalBodies,[a,b]);
  await open(pair);assert.deepEqual((await save()).canonicalBodies,[a,b]);
  assert.match(await run("Volume"),/Volume total: 6 m³/);
  await run("Top");await run("ZoomExtents");await wait(650);
  const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(10,.25,3));
  await p.keyboard.down("Control");await p.keyboard.down("Shift");
  await p.mouse.click(c.x+c.width/2-3*k,c.y+c.height/2);
  await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(350);
  await run("ExactResize +0.5 Preview");
  const panel=p.locator('[data-exact-preview="ready"]');
  await panel.waitFor({timeout:6000});assert.ok((await panel.innerText()).includes(a.shell.topFace));
  assert.deepEqual((await save()).canonicalBodies,[a,b]);
  await panel.getByRole("button",{name:"Confirm"}).click();await wait(450);
  const after=await save();
  assert.equal(after.canonicalBodies[0].shell.id,a.shell.id);
  assert.notDeepEqual(after.canonicalBodies[0],a);
  assert.deepEqual(after.canonicalBodies[1],b);
  assert.deepEqual(after.meshes[1],pair.meshes[1]);
  assert.match(await run("Volume"),/Volume total: 6[.]5 m³/);
  await run("Undo");assert.deepEqual((await save()).canonicalBodies,[a,b]);
  console.log("PASS Pair: second rejected, Esc, Open, undo depth, reopen and independent top resize");
};
