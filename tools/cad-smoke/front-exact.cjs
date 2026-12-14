// FRONT_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (VITE_CANONICAL_KERNEL=1).
module.exports=async function front({p,run,save,open,canvas,wait,cmd,assert}){
  const outline=(id,xz)=>({id,name:id,kind:"Polyline",closed:true,layer:"Default",
    points:xz.map(([x,z])=>({x:x+10,y:7,z:z+9}))});
  const curves=[outline("window",[[2,1],[4,1],[4,2],[2,2]]),outline("frame",[[0,0],[6,0],[6,4],[0,4]])];
  const base=await save();
  const load=async doc=>{
    await open(doc);
    await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:7000});
  };
  const command="ExactExtrude 0.2 Front Hole";
  const sloped=structuredClone(curves);sloped[1].points[1].y+=.001;
  await load({...base,curves:sloped});await run("SelAll");await run(command);
  assert.deepEqual((await save()).curves,sloped);
  await load({...base,curves});await run("Front");await run("SelAll");await run(command);
  await p.getByText(/Rust B-Rep · 4[.]4/).first().waitFor({timeout:7000});
  const doc=await save(),[body]=doc.canonicalBodies;
  assert.equal(doc.schemaVersion,5);assert.equal(doc.curves.length,0);
  assert.deepEqual(body.placement,{origin:{x:10,y:7,z:9},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}});
  assert.equal(body.faces.find(f=>f.id===body.shell.topFace).loops.length,2);
  const bounds=(doc,minY)=>{
    const ys=doc.meshes[0].positions.map(v=>v[1]);
    assert.ok(Math.abs(Math.min(...ys)-minY)<1e-6);assert.equal(Math.max(...ys),7);
  };
  bounds(doc,6.8);
  await run("Undo");const undone=await save();
  assert.equal(undone.schemaVersion,2);assert.deepEqual(undone.curves,curves);assert.deepEqual(undone.meshes,[]);
  await run("Redo");assert.deepEqual((await save()).canonicalBodies,[body]);
  const pick=async()=>{
    await run("Top");await run("Front");await run("ZoomExtents");await wait(650);
    const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(6,4,.2));
    const click=async(x,z)=>{
      await p.keyboard.down("Control");await p.keyboard.down("Shift");
      await p.mouse.click(c.x+c.width/2+(x-3)*k,c.y+c.height/2-(z-2)*k);
      await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(350);
      return p.evaluate(()=>window.exactScenes.map(scene=>scene.getObjectByName("SubObjectHighlightFill"))
        .find(Boolean)?.geometry.getAttribute("position").count??0);
    };
    assert.equal(await click(3,1.5),0);assert.equal(await click(1,3),24);
    await p.getByText(/Face 8 tris · 22[.]00/).first().waitFor({timeout:3000});
    await run("ExactResize +0.05 Preview");
    const ready=p.locator('[data-exact-preview="ready"]');
    await ready.waitFor({timeout:6000});assert.ok((await ready.innerText()).includes(body.shell.topFace));
    assert.deepEqual((await save()).canonicalBodies,[body]);
    return ready;
  };
  const ready=await pick();await ready.getByRole("button",{name:"Confirm"}).click();
  await p.locator("[data-exact-preview]").waitFor({state:"detached",timeout:5000});
  const edited=await save();bounds(edited,6.75);
  assert.match(await run("Volume"),/Volume total: 5[.]5/);
  await load(doc);assert.deepEqual((await save()).canonicalBodies,[body]);
  await pick();await cmd.press("Escape");assert.deepEqual((await save()).canonicalBodies,[body]);
  console.log("PASS Front: 22m² at Y=7 to 6.8; resize to 6.75; window misses; Undo and reopen");
};
