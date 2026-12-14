// HOLE_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (WASM build).
module.exports=async function pierced({p,run,save,open,canvas,wait,cmd,assert}) {
  const curve=(id,xy)=>({id,name:id,kind:"Polyline",layer:"Default",closed:true,points:xy.map(([x,y])=>({x,y,z:0}))});
  const slab=curve("slab",[[0,0],[6,0],[6,4],[0,4]]);
  const hole=curve("opening",[[2,1],[4,1],[4,2],[2,2]]);
  const doc=await save(), command="ExactExtrude 0.2 Hole";
  const intact=async curves=>{
    const d=await save();
    assert.equal(d.schemaVersion,2);
    assert.deepEqual(d.curves,curves);
    assert.deepEqual(d.meshes,[]);
  };
  // Bounds nest, but the opening actually falls in the missing quadrant of an L.
  const concave=curve("slab",[[0,0],[6,0],[6,0.5],[1,0.5],[1,4],[0,4]]);
  await open({...doc,curves:[concave,hole]});
  await run("SelAll");await run(command);
  await p.getByText(/invalidProfile/).first().waitFor({timeout:6000});
  await intact([concave,hole]);
  await open({...doc,curves:[hole,slab]});
  await run("SelAll");await run("ExactExtrude 0.2");
  await intact([hole,slab]);
  // Hold a real request until a new command has invalidated its ticket.
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    Worker.prototype.postMessage=function(data,...args){
      if (!data?.input?.includes("createPiercedProfile")) return post.call(this,data,...args);
      Worker.prototype.postMessage=post;
      window.releaseCreation=()=>new Promise(resolve=>{
        const handler=e=>{
          if(e.data?.id!==data.id)return;
          this.removeEventListener("message",handler);resolve();
        };
        this.addEventListener("message",handler);post.call(this,data,...args);
      });
    };
  });
  await run(command);
  await p.waitForFunction(()=>!!window.releaseCreation,null,{timeout:5000});
  await run("Top"); await p.evaluate(()=>window.releaseCreation());
  await intact([hole,slab]);
  await run(command);await p.getByText(/Rust Prism · 4[.]4/).first().waitFor({timeout:6000});
  const created=await save();
  assert.equal(created.schemaVersion,3);
  assert.equal(created.exactBodies[0].version,4);
  assert.equal(created.meshes.length,1);
  assert.equal(created.meshes[0].indices.length,96);
  assert.deepEqual(created.curves,[]);
  const top=created.exactBodies[0].body.shellId+"/face/z+";
  await run("Undo");await intact([hole,slab]);
  await run("Redo");assert.deepEqual((await save()).exactBodies,created.exactBodies);
  const pick=async()=>{
    await run("Top");await run("ZoomExtents");await wait(750);
    const c=await canvas.boundingBox();
    const click=async fraction=>{
      await p.keyboard.down("Control");await p.keyboard.down("Shift");
      await p.mouse.click(c.x+c.width*.507,c.y+c.height*fraction);
      await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(450);
      return p.evaluate(()=>window.exactScenes.map(s=>s.getObjectByName("SubObjectHighlightFill"))
        .find(Boolean)?.geometry.getAttribute("position").count ?? 0);
    };
    assert.equal(await click(.565),0);
    assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Sub-object selection cleared/);
    assert.equal(await click(.36),24);
    console.log("Void missed, cap highlight 8 triangles");
  };
  const panel=p.locator('[data-exact-preview="ready"]');
  const resize=async()=>{
    await run("ExactResize -0.05 Preview");
    await panel.waitFor({timeout:5000});
    assert.ok((await panel.innerText()).includes(top));
  };
  await pick();await resize();await cmd.press("Escape");
  await panel.waitFor({state:"hidden",timeout:3000});
  assert.deepEqual((await save()).exactBodies,created.exactBodies);
  await resize();await panel.getByRole("button",{name:"Confirm"}).press("Enter");
  await wait();await run("Volume");
  const volume=Number(/Volume total: ([0-9.]+)/.exec(await p.locator(".command-bar__log-text").last().textContent())?.[1]);
  assert.ok(Math.abs(volume-3.3)<1e-10);
  const edited=await save();
  await run("Undo");assert.deepEqual((await save()).exactBodies,created.exactBodies);
  await open(edited);assert.deepEqual((await save()).exactBodies,edited.exactBodies);
  await pick();await resize();await cmd.press("Escape");
  assert.deepEqual((await save()).exactBodies,edited.exactBodies);
  console.log("PASS pierced",top);
};
