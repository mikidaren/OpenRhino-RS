// NORMAL_ONLY=1 node tools/cad-smoke/exact-box.cjs HANDLES_PORT
module.exports=async function normal({p,run,save,open,canvas,wait,cmd,assert}) {
  await open(require("./legacy-exact-v4.json"));
  await p.waitForFunction(()=>[...document.querySelectorAll(".command-bar__log-text")].some(el=>/Opened project/.test(el.textContent)),null,{timeout:10000});
  const before=await save();
  assert.equal(before.schemaVersion,5);
  const [a,b]=before.canonicalBodies;
  const intact=async()=>assert.deepEqual((await save()).canonicalBodies,[a,b]);
  const pick=async(x,y)=>{
    const c=await canvas.boundingBox(), k=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(c.x+c.width/2+(x-8.5)*k,c.y+c.height/2-(y-1.25)*k);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait();
    assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Sub-object selected: Face/);
  };
  const ready=p.locator('[data-exact-preview="ready"]');
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.handleOps=[];
    Worker.prototype.postMessage=function(data,...args){
      if(data?.protocolVersion===1)window.handleOps.push(data.op);
      return post.call(this,data,...args);
    };
  });
  const neighbour=async()=>p.evaluate(id=>{
    let geometry;
    for(const scene of window.exactScenes)scene.traverse(o=>{
      if(o.isMesh&&o.userData.meshId===id)geometry=[o.geometry.uuid,o.children.find(c=>c.userData.edgeForMeshId===id)?.geometry.uuid].join(":");
    });
    return geometry;
  },b.shell.id);
  const drag=async cancel=>{
    await run("Top");await run("ZoomExtents");await wait(700);await pick(1,3);
    await run("Front");await run("ZoomExtents");await wait(700);
    const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    const pt=await p.evaluate(()=>{
      const g=window.exactScenes.map(s=>s.getObjectByName("RhinoGumball")).find(g=>g?.visible);
      let tip=null;
      g?.traverse(o=>{
        if(o.userData.rhinoHandle?.kind==="move"&&o.userData.rhinoHandle.axisIndex===2){
          const cone=o.parent.children[1];
          tip=cone.getWorldPosition(cone.position.clone()).toArray();
        }
      });
      return tip;
    });
    assert.ok(pt);
    const x=c.x+c.width/2+(pt[0]-8.5)*k,y=c.y+c.height/2-(pt[2]-1)*k;
    const uuid=await neighbour();assert.match(uuid,/^[0-9a-f-]+:[0-9a-f-]+$/i);
    const len=await p.evaluate(()=>window.handleOps.length);
    await p.mouse.move(x,y);await p.mouse.down();await p.mouse.move(x,y-21,{steps:8});await wait(300);
    assert.ok(await p.getByText(/^ExactResize [+-]/).count());
    assert.equal(await p.evaluate(()=>window.handleOps.length),len);
    if(cancel) await p.keyboard.press("Escape");
    await p.mouse.up();await wait(400);
    if(cancel){assert.equal(await p.evaluate(()=>window.handleOps.length),len);await intact();return;}
    await ready.waitFor({timeout:5000});
    assert.ok((await ready.innerText()).includes(a.shell.topFace));await intact();
    assert.equal(await neighbour(),uuid);return uuid;
  };
  await drag(false);await cmd.press("Escape");await intact();
  await drag(true);
  const uuid=await drag(false);await ready.getByRole("button",{name:"Confirm"}).click();
  await p.locator("[data-exact-preview]").waitFor({state:"detached",timeout:5000});
  const changed=await save();
  assert.notDeepEqual(changed.canonicalBodies[0],a);assert.deepEqual(changed.canonicalBodies[1],b);
  assert.equal(await neighbour(),uuid);
  assert.deepEqual(await p.evaluate(()=>window.handleOps),["open","preview","open","preview","commit"]);
  await run("Undo");await intact();
  console.log("PASS pointer preview, Escape during drag and preview, Save and Undo",await p.evaluate(()=>window.handleOps));
};
