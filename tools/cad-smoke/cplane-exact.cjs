// CPLANE_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (VITE_CANONICAL_KERNEL=1)
module.exports=async function cplane({p,run,save,open,canvas,wait,assert}){
  const base=await save();
  const ring=(id,x,y,w,h)=>({id,name:id,kind:"Polyline",closed:true,layer:"Default",
    points:[[x,y],[x+w,y],[x+w,y+h],[x,y+h]].map(([u,v])=>({x:10+.6*u,y:7+.8*u,z:9+v}))});
  const shell=ring("wall",0,0,6,4),win=ring("window",2,1,2,1),other=ring("other",.5,2.5,1,1);
  const setup=async curves=>{
    await open({...base,curves});
    await run("CPlane3Pt Origin=10,7,9 XPoint=13,11,9 YPoint=10,7,10");
    await run("SelAll");
  };
  const command="ExactExtrude 0.2 CPlane Hole";
  const curves=[win,shell];
  const output=process.env.CPLANE_STEP_PROOF_DIR;
  if(output){
    // Dedicated proof: reopen the saved graph before exporting each whole
    // solid. No STEP download or OCCT prerequisite in ordinary CPlane smoke.
    const fs=require("node:fs"),path=require("node:path");
    fs.mkdirSync(output,{recursive:true});
    for(const n of [1,2]){
      await setup(n===1?curves:[win,other,shell]);
      await run(n===1?command:command+"s");
      await p.getByText(/Rust B-Rep ·/).first().waitFor({timeout:7000});
      const saved=await save();
      assert.equal(saved.canonicalBodies.length,1);
      const [solid]=saved.canonicalBodies;
      assert.equal(solid.faces.find(f=>f.id===solid.shell.topFace).loops.length,n+1);
      await open(saved);
      await run("SelAll");
      assert.match(await run("Volume"),n===1?/Volume total: 4[.]4/:/Volume total: 4[.]2/);
      const pending=p.waitForEvent("download",{predicate:d=>d.suggestedFilename()==="TOMO3D.step",timeout:8000});
      await run("ExactExportSTEP");
      const file=path.join(output,n+".stp");
      await (await pending).saveAs(file);
      assert.match(fs.readFileSync(file,"utf8"),/^ISO-10303-21;/);
      assert.deepEqual((await save()).canonicalBodies,[solid]);
    }
    console.log("PASS reopened CPlane walls: single and double-window AP214 downloads");
    return;
  }
  await setup(curves);await run(command);
  await p.getByText(/Rust B-Rep/).first().waitFor({timeout:5500});
  const doc=await save(),[body]=doc.canonicalBodies;
  assert.equal(doc.schemaVersion,5);assert.equal(doc.curves.length,0);
  assert.deepEqual(body.placement.origin,{x:10,y:7,z:9});
  assert.ok(Math.abs(body.placement.normal.x-.8)<1e-12 && Math.abs(body.placement.normal.y+.6)<1e-12);
  assert.equal(body.faces.find(f=>f.id===body.shell.topFace).loops.length,2);
  assert.match(await run("Volume"),/Volume total: 4[.]4/);
  await run("Undo");const undone=await save();
  assert.deepEqual(undone.curves,curves);assert.deepEqual(undone.meshes,[]);
  await run("Redo");assert.deepEqual((await save()).canonicalBodies,[body]);
  await open(doc);assert.deepEqual((await save()).canonicalBodies,[body]);
  await run("Top");await run("Front");await run("ZoomExtents");await wait(650);
  const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(3.76,4.92,4));
  const pick=async(u,v)=>{
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(c.x+c.width/2+(.6*(u-3)+.08)*k,c.y+c.height/2-(v-2)*k);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(350);
    return p.evaluate(()=>window.exactScenes.map(scene=>scene.getObjectByName("SubObjectHighlightFill"))
      .find(Boolean)?.geometry.getAttribute("position").count??0);
  };
  assert.equal(await pick(3,1.5),0);assert.equal(await pick(1,3),24);
  await run("ExactResize +0.05 Preview");
  const ready=p.locator('[data-exact-preview="ready"]');
  await ready.waitFor({timeout:6000});assert.ok((await ready.innerText()).includes(body.shell.topFace));
  assert.deepEqual((await save()).canonicalBodies,[body]);
  await ready.getByRole("button",{name:"Confirm"}).click();
  await p.locator("[data-exact-preview]").waitFor({state:"detached",timeout:5000});
  assert.match(await run("Volume"),/Volume total: 5[.]5/);
  await run("Undo");assert.deepEqual((await save()).canonicalBodies,[body]);
  for(const [selected,suffix,volume] of [[[shell],"",4.8],[[win,other,shell]," Holes",4.2]]) {
    await setup(selected);await run("ExactExtrude 0.2 CPlane"+suffix);
    await wait(450);assert.ok((await run("Volume")).includes("Volume total: "+volume));
    const built=(await save()).canonicalBodies[0];
    assert.equal(built.faces.find(f=>f.id===built.shell.topFace).loops.length,selected.length);
  }
  // Release a genuine Worker reply after changing the live construction plane.
  await setup(curves);
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    Worker.prototype.postMessage=function(data,...rest){
      if(!data?.input?.includes('"createWorldProfile"')) return post.call(this,data,...rest);
      Worker.prototype.postMessage=post;
      this.addEventListener("message",({data:reply})=>{
        if(reply.id===data.id) window.stalePlaneReturned=JSON.parse(reply.output).ok;
      });
      window.releaseOldPlane=()=>post.call(this,data,...rest);
    };
  });
  await run(command);await p.waitForFunction(()=>window.releaseOldPlane!==undefined);
  await run("CPlaneWorldTop");await p.evaluate(()=>window.releaseOldPlane());
  await p.waitForFunction(()=>window.stalePlaneReturned===true,null,{timeout:7000});
  const still=await save();
  assert.deepEqual(still.curves,curves);assert.deepEqual(still.meshes,[]);
  assert.deepEqual(still.cplane.origin,[0,0,0]);
  const bad=structuredClone(curves);bad[0].points[1].x+=8e-6;bad[0].points[1].y-=6e-6;
  await setup(bad);await run(command);await wait(500);
  assert.deepEqual((await save()).curves,bad);
  console.log("PASS CPlane: 3-point frame, 0/1/2 windows, face pick, resize, save, undo, late Worker discard, reject drift.");
};
