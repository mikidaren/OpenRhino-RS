// POINTER_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT
module.exports=async function pointer({p,run,save,open,canvas,wait,assert}){
  await run("Box 4 3 2");await run("Top");await run("ZoomExtents");await wait(700);
  const before=await save(),c=await canvas.boundingBox();
  assert.equal(before.meshes.length,1);
  const cx=c.x+c.width/2,cy=c.y+c.height/2,k=Math.min(c.width,c.height)/(1.08*Math.hypot(4,3,2));
  const meshPosition=()=>p.evaluate(id=>{
    let point;
    for(const scene of window.exactScenes)scene.traverse(o=>{
      if(o.userData.meshId===id && o.isMesh)point=o.position.toArray();
    });
    return point;
  },before.meshes[0].id);
  const start=await meshPosition();assert.ok(start);
  await p.evaluate(()=>window.addEventListener("pointerdown",e=>window.dragId=e.pointerId,true));
  const grab=async()=>{
    await run("SelNone");await p.mouse.click(cx,cy);await wait();
    const d=await p.evaluate(()=>{
      const g=window.exactScenes.map(s=>s.getObjectByName("RhinoGumball")).find(g=>g?.visible);
      let offset;
      g?.traverse(o=>{
        if(o.userData.rhinoHandle?.kind==="move"&&o.userData.rhinoHandle.axisIndex===0){
          const cone=o.parent.children[1];
          offset=cone.getWorldPosition(cone.position.clone()).x-g.position.x;
        }
      });
      return offset;
    });
    assert.ok(d>0,"left-click should select the box");
    await p.mouse.move(cx+d*k,cy);await p.keyboard.down("Alt");await p.mouse.down();
    await p.mouse.move(cx+d*k+42,cy,{steps:7});await wait(250);
  };
  // Same ID in another document is not authority for the pending drag.
  const other=structuredClone(before);other.meshes[0].name="replacement";
  await grab();await open(other);
  await p.waitForFunction(()=>[...document.querySelectorAll(".command-bar__log-text")].some(el=>/Opened project/.test(el.textContent)),null,{timeout:6000});
  await p.mouse.up();await p.keyboard.up("Alt");await wait();
  const fresh=await save();
  console.log("drag across open",fresh.meshes.map(m=>m.name));
  assert.deepEqual(fresh.meshes,other.meshes);
  await open(before);await run("Top");await run("ZoomExtents");await wait(600);
  await grab();await p.keyboard.press("Escape");await p.mouse.up();await p.keyboard.up("Alt");await wait();
  const after=await save();
  console.log("Alt drag, Esc, release:",before.meshes.length,after.meshes.length);
  assert.deepEqual(after.meshes,before.meshes);assert.deepEqual(await meshPosition(),start);
  await grab();
  const moved=await meshPosition();assert.notDeepEqual(moved,start);
  await p.evaluate(()=>{
    window.dispatchEvent(new PointerEvent("pointermove",{pointerId:window.dragId+1,clientX:80,clientY:160,buttons:1}));
    window.dispatchEvent(new PointerEvent("pointerup",{pointerId:window.dragId+1}));
  });
  assert.deepEqual(await meshPosition(),moved);
  await p.evaluate(()=>window.dispatchEvent(new PointerEvent("pointercancel",{pointerId:window.dragId})));
  await p.mouse.up();await p.keyboard.up("Alt");await wait();
  assert.deepEqual((await save()).meshes,before.meshes);assert.deepEqual(await meshPosition(),start);
  await grab();await p.mouse.up();await p.keyboard.up("Alt");await wait();
  const copy=await save();assert.equal(copy.meshes.length,2);
  await run("Undo");assert.deepEqual((await save()).meshes,before.meshes);
  await run("Perspective");await run("ZoomExtents");await wait(500);
  await p.evaluate(()=>{
    for(const s of window.exactScenes){
      if(!s.getObjectByName("RhinoGumball"))continue;
      const original=s.onBeforeRender;
      s.onBeforeRender=function(r,scene,c,...rest){
        if(c.isPerspectiveCamera)window.cameraRotation=c.quaternion.toArray();
        return original.call(this,r,scene,c,...rest);
      };
    }
  });
  await p.mouse.move(cx,cy);await p.mouse.down({button:"right"});await wait(240);
  const initial=await p.evaluate(()=>window.cameraRotation);assert.ok(initial);
  await p.mouse.move(cx+86,cy+21,{steps:12});await p.mouse.up({button:"right"});await wait(400);
  assert.notDeepEqual(await p.evaluate(()=>window.cameraRotation),initial);
  assert.deepEqual((await save()).meshes,before.meshes);
  console.log("PASS left-select, Alt+Esc/foreign move/up/pointercancel no writes, Alt-copy Undo, RMB orbit");
};
