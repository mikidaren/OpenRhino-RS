/* Validation harness only. Run against a verified, unmodified 1857ed2 stock dist. */
const assert=require("node:assert/strict");
const {mkdirSync,writeFileSync}=require("node:fs");
const {chromium}=require("playwright");
const args=Object.fromEntries(process.argv.slice(2).map(v=>v.split(/=(.*)/s).slice(0,2)));
assert.equal(args["--commit"],"1857ed2cd42695baf1f20e65a1115bf9076857ae");
assert.ok(args["--url"]&&args["--out"],"Expected --url=… --out=… --commit=<pinned product commit>");
const out=args["--out"];mkdirSync(out,{recursive:true});
const rows=[];
const dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const unit=a=>{const n=Math.hypot(...a);return a.map(v=>v/n);};
// Published stock camera configured for a fresh single Perspective. No viewport internals.
function stockProject(box,point){
  const z=unit([1,-1,.62]),x=unit(cross([0,0,1],z)),y=cross(z,x);
  const eye=[0,0,10].map((v,i)=>v+95*z[i]);
  const w=point.map((v,i)=>v-eye[i]),depth=-dot(z,w);
  const halfY=Math.tan(Math.PI/8)*depth;
  assert.ok(halfY>0&&Number.isFinite(halfY));
  return [0.5+dot(x,w)/(2*halfY*(box.width/box.height)),0.5-dot(y,w)/(2*halfY)];
}
const waitRead=(page,revision,undoDepth)=>page.waitForFunction(({revision,undoDepth})=>
  window.__moveWireV2.find(row=>row.direction==="recv"&&row.value.ok===true&&row.value.revision===revision&&row.value.result?.op==="read"&&row.value.result.undoDepth===undoDepth),{revision,undoDepth}).then(h=>h.jsonValue());
async function main(){
  const browser=await chromium.launch({headless:true,args:["--use-gl=angle","--use-angle=swiftshader","--enable-webgl","--enable-unsafe-swiftshader"]});
  const page=await browser.newPage({viewport:{width:1440,height:960},acceptDownloads:true,locale:"en-US"});
  await page.addInitScript(()=>{
    window.__moveWireV2=[];
    const WorkerCtor=window.Worker;
    const observe=(direction,raw)=>{try{const value=JSON.parse(raw);if(value.protocolVersion===2)window.__moveWireV2.push({direction,value});}catch{}};
    window.Worker=class extends WorkerCtor{
      constructor(...args){super(...args);super.addEventListener("message",ev=>observe("recv",ev.data?.output));}
      postMessage(...args){observe("send",args[0]?.input);return super.postMessage(...args);}
    };
  });
  const countMove=()=>page.evaluate(()=>window.__moveWireV2.filter(r=>r.direction==="send"&&r.value.command?.type==="move").length);
  try{
    await page.goto(args["--url"]); 
    const input=page.getByRole("textbox",{name:"Rhino command input",exact:true});
    const actualCanvas=page.locator("canvas[data-model-viewport=true]").first();
    const cmd=async text=>{await input.fill(text);await input.press("Enter");};
    const log=text=>page.getByText(text,{exact:true}).last();
    const prompt=page.locator(".command-bar__prompt-inline .command-bar__prompt-text");
    const exactPrompt=async text=>{await prompt.filter({hasText:new RegExp("^"+text+"$")}).waitFor({state:"visible"});};
    let bounds;
    const click=async(x,y)=>{
      const point=[bounds.x+bounds.width*x,bounds.y+bounds.height*y];
      const target=await actualCanvas.evaluate((canvas,[px,py])=>{
        const hit=document.elementFromPoint(px,py);
        return {isCanvas:hit===canvas,tag:hit?.tagName,className:hit?.getAttribute("class")};
      },point);
      rows.push({fraction:[x,y],css:point,target});
      assert.equal(target.isCanvas,true,"The intended model canvas was not the pointer event target");
      await page.mouse.click(...point);
    };
    await actualCanvas.waitFor({state:"visible"});
    const beforeBox=await actualCanvas.screenshot({animations:"disabled",path:out+"/before-box.png"});
    await cmd("Box Width=4m Depth=3m Height=2m");
    const base=await waitRead(page,1,1);
    const initial=base.value.result.views.find(v=>v.display.kind==="body");
    assert.ok(initial&&initial.entityId);
    await log("Created exact Box.").waitFor({state:"attached"});
    // Same camera; wait real rendering frames without changing any product state.
    await page.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(ok)))));
    const afterBox=await actualCanvas.screenshot({animations:"disabled",path:out+"/after-box.png"});
    bounds=await actualCanvas.boundingBox();assert.ok(bounds);
    // [0,0,0] is strictly inside the default centered Box; full stock screenshot
    // from the prior attempt placed the true owner around CSS (726.5,586).
    const projected=stockProject(bounds,[0,0,0]);
    writeFileSync(out+"/owner-projection.json",JSON.stringify({bounds,world:[0,0,0],projected,physicalBase:[.27,.66],physicalTarget:[.48,.68],snapshotBytes:[beforeBox.length,afterBox.length]},null,2));
    await click(...projected);
    await log("Exact body selected.").waitFor({state:"attached",timeout:5000});
    assert.equal(await countMove(),0);
    await cmd("Move");
    await exactPrompt("Point to move from:");
    await click(.27,.66);
    await exactPrompt("Point to move to:");
    await page.keyboard.press("Escape");
    await prompt.waitFor({state:"detached"});
    assert.equal(await countMove(),0,"Escape after first pickup must not submit Move");
    await cmd("Move");
    await exactPrompt("Point to move from:");
    await click(.27,.66);
    await exactPrompt("Point to move to:");
    assert.equal(await countMove(),0,"first snapped point must not submit Move");
    await click(.48,.68);
    await log("Exact Move complete.").waitFor({state:"attached"});
    const after=await waitRead(page,2,2);
    const wire=await page.evaluate(()=>window.__moveWireV2.filter(r=>r.direction==="send"&&r.value.command?.type==="move"));
    assert.equal(wire.length,1);
    const request=wire[0].value,{x,y,z}=request.command.world_displacement;
    assert.equal(request.expectedRevision,1);assert.equal(request.command.body,initial.entityId);
    assert.ok([x,y,z].every(Number.isFinite));assert.ok(Math.hypot(x,y)>0.01);assert.ok(Math.abs(z)<1e-8,"default World Top free picks are coplanar");
    const moved=after.value.result.views.find(v=>v.entityId===initial.entityId);
    assert.ok(moved);
    for(const axis of ["x","y","z"])assert.ok(Math.abs(moved.display.placement.origin[axis]-initial.display.placement.origin[axis]-request.command.world_displacement[axis])<1e-8);
    await cmd("Undo");
    const undo=await waitRead(page,3,1);
    assert.deepEqual(undo.value.result.views.find(v=>v.entityId===initial.entityId).display.placement,initial.display.placement);
    assert.equal(await countMove(),1,"undo must not replay Move");
    writeFileSync(out+"/result.json",JSON.stringify({commit:args["--commit"],pointerFractions:rows,request,base:base.value.result,after:after.value.result,undo:undo.value.result},null,2));
  }finally{
    writeFileSync(out+"/actual-pointer-targets.json",JSON.stringify(rows,null,2));
    writeFileSync(out+"/worker.ndjson",(await page.evaluate(()=>window.__moveWireV2??[])).map(v=>JSON.stringify(v)).join("\n")+"\n");
    await page.screenshot({path:out+"/move.png"});
    await browser.close();
  }
}
main().catch(e=>{console.error(e.stack??e);process.exitCode=1;});
