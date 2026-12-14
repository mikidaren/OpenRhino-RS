module.exports=async function placed({p,run,save,open,canvas,wait,assert}) {
 const origin=[100000000.125,-40000000.375,1000000.25];
 await run("ExactBox 0.125 0.125 0.125 Origin="+origin.join(",")+" Yaw=37");
 await wait(800);
 const original=await save();
 const archive=d=>d.exactBodies[0];
 assert.equal(original.schemaVersion,3);
 const {body,version}=archive(original);
 assert.equal(version,2);
 assert.deepEqual(body.placement.origin,origin);
 const id=body.local.shellId,theta=37*Math.PI/180;
 const width=.125*(Math.cos(theta)+Math.sin(theta));
 assert.ok(Math.abs(body.placement.xAxis[1]-Math.sin(theta))<1e-12);
 const check=async(height,highlight=false)=>{
   await wait(900);
   const found=await p.evaluate(id=>{
     const found=[];
     for(const scene of window.exactScenes) {
       scene.updateMatrixWorld(true);
       scene.traverseVisible(node=>{
         if(!node.isMesh || !(node.userData.meshId===id || node.name==="SubObjectHighlightFill"))return;
         const points=node.geometry.getAttribute("position");
         const vertices=Array.from({length:points.count},(_,i)=>node.position.clone().fromBufferAttribute(points,i).applyMatrix4(node.matrixWorld).toArray());
         found.push({shell:node.userData.meshId===id,offset:node.position.toArray(),dims:[0,1,2].map(i=>[Math.min(...vertices.map(v=>v[i])),Math.max(...vertices.map(v=>v[i]))])});
       });
     }
     return found;
   },id);
   console.log("GPU",JSON.stringify(found));
   assert.equal(found.filter(f=>f.shell).length,1);
   if(highlight)assert.equal(found.filter(f=>!f.shell).length,1);
   for(const f of found){
     assert.deepEqual(f.offset,origin);
     assert.ok(Math.abs(f.dims[0][1]-f.dims[0][0]-width)<1e-6);
     if(f.shell)assert.ok(Math.abs(f.dims[2][1]-origin[2]-height)<1e-6);
   }
 };
 const pick=async()=>{
   await run("Top");await run("ZoomExtents");await wait(900);
   const c=await canvas.boundingBox();
   await p.keyboard.down("Control");await p.keyboard.down("Shift");
   await p.mouse.click(c.x+c.width*.505,c.y+c.height*.503);
   await p.keyboard.up("Shift");await p.keyboard.up("Control");
   await p.getByText(/Sub-object selected: Face/).first().waitFor({timeout:4000});
 };
 await pick();
 await check(.125,true);
 await run("ExactResize 0.0625 Preview");
 const ready=p.locator('[data-exact-preview="ready"]');
 await ready.waitFor({timeout:5000});
 assert.ok((await ready.innerText()).includes(id+"/face/z+"));
 await check(.1875);
 assert.deepEqual(archive(await save()),archive(original));
 await ready.getByRole("button",{name:"Confirm"}).press("Enter");
 await check(.1875);
 const edited=await save();
 assert.deepEqual(archive(edited).body.placement,body.placement);
 assert.match(await run("Volume"),/0\.0029296875 m³/);
 await run("Undo");assert.deepEqual(archive(await save()),archive(original));
 await check(.125);
 await open(edited);
 await pick();await check(.1875,true);
 assert.ok((await run("ExactResize -0.0625")).includes(id+"/face/z+"));await wait(500);
 assert.deepEqual(archive(await save()),archive(original));
 console.log("PASS placed");
};
